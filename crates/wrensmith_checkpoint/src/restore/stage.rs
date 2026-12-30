// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use wrensmith_project::{copy_to_new_file, flush_file, flush_folder, move_to_free_place};

use super::plan::{Plan, Put, WhyKept};
use crate::contents::{Contents, Hash};
use crate::listing::Entry;
use crate::rights::Rights;
use crate::scan::RESTORING;
use crate::work::{Step, in_threads};
use crate::written::Written;
use crate::{RestoreError, StoreError, Work};

/// The earlier files, whole and on the disk where they have to be, before anything changes there.
///
/// They stand in a folder that only the user can open. A second disk in the project has a folder of its
/// own, because a file can get another name in one step only on its own disk.
#[derive(Debug)]
pub(super) struct Stage {
    folders: Vec<Folder>,
    /// The folder and the number for each path that changes.
    spots: BTreeMap<PathBuf, Spot>,
    /// The paths whose file or link is ready.
    ready: BTreeSet<PathBuf>,
}

#[derive(Debug)]
struct Folder {
    /// Its path from the folder of the project.
    path: PathBuf,
    made: TempDir,
    /// Where another disk begins that it lies on.
    disk: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug)]
struct Spot {
    folder: usize,
    number: usize,
}

/// Turns an error of the disk of the project into words. Nothing has changed there yet.
fn cannot(source: io::Error) -> RestoreError {
    if source.kind() == io::ErrorKind::StorageFull {
        RestoreError::ProjectDiskFull
    } else {
        RestoreError::Prepare(source)
    }
}

/// Whether the system does not let us change a folder.
fn is_refused(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    )
}

impl Stage {
    /// Makes our folders, and tries in each folder that changes whether the system lets us do so.
    pub(super) fn new(root: &Path, plan: &Plan) -> Result<Self, RestoreError> {
        let mut stage = Self {
            folders: Vec::new(),
            spots: BTreeMap::new(),
            ready: BTreeSet::new(),
        };
        let mut refused = BTreeSet::new();
        for path in plan.rights.keys() {
            let full = root.join(path);
            let found = match full.symlink_metadata() {
                // Somebody deleted it since it was recorded, so there is nothing to open.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                found => found.map_err(cannot)?,
            };
            // Giving it the rights that it has changes nothing, and only the owner may do it.
            match Rights::of(&found).map_or(Ok(()), |rights| rights.give_folder(&full)) {
                Err(error) if is_refused(&error) => drop(refused.insert(path.clone())),
                tried => tried.map_err(cannot)?,
            }
        }
        // The folder of ours for each folder that changes.
        let mut known: BTreeMap<PathBuf, usize> = BTreeMap::new();
        let files: BTreeSet<&PathBuf> = plan.put.keys().chain(plan.remove.keys()).collect();
        let folders = plan.make_folders.keys().chain(&plan.remove_folders);
        for path in files.iter().copied().chain(folders) {
            let above = nearest(root, path);
            if refused.contains(&above) {
                continue;
            }
            let folder = if let Some(folder) = known.get(&above) {
                *folder
            } else {
                // One that is closed now is opened later.
                let is_opened = plan.rights.contains_key(&above);
                match stage.folder_for(root, &above, is_opened) {
                    Err(error) if is_refused(&error) => {
                        refused.insert(above);
                        continue;
                    }
                    folder => {
                        let folder = folder.map_err(cannot)?;
                        known.insert(above, folder);
                        folder
                    }
                }
            };
            // A file that becomes a folder comes by twice.
            if files.contains(path) && !stage.spots.contains_key(path) {
                let number = stage.spots.len();
                stage.spots.insert(path.clone(), Spot { folder, number });
            }
        }
        if refused.is_empty() {
            Ok(stage)
        } else {
            Err(RestoreError::NoRights(
                refused.into_iter().map(Into::into).collect(),
            ))
        }
    }

    /// Returns our folder from which files can move into a folder of the project.
    fn folder_for(&mut self, root: &Path, above: &Path, is_opened: bool) -> io::Result<usize> {
        let highest = same_disk(root, above);
        let place = self
            .folders
            .iter()
            .position(|one| one.path.parent().is_some_and(|parent| parent == highest));
        let place = match place {
            Some(place) => place,
            None => match self.make(root, &highest, &highest) {
                // The highest folder of a disk often belongs to the system.
                Err(error) if is_refused(&error) && highest != above => {
                    self.make(root, above, &highest)?
                }
                made => made?,
            },
        };
        if is_opened {
            return Ok(place);
        }
        match self.probe(root, above, place) {
            // NOTE: rename(2) of Linux; one disk can be connected at two places, and then the system
            // moves nothing between them.
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                let own = self.make(root, above, above)?;
                self.probe(root, above, own)?;
                Ok(own)
            }
            Err(error) => Err(error),
            Ok(()) => Ok(place),
        }
    }

    /// Makes a folder of ours in a folder of the project. Its disk begins at `disk`.
    fn make(&mut self, root: &Path, above: &Path, disk: &Path) -> io::Result<usize> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(RESTORING);
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let folder = builder.tempdir_in(root.join(above))?;
        // Git shows these files otherwise in a project that does not ignore them.
        fs::write(folder.path().join(".gitignore"), "*\n")?;
        fs::write(folder.path().join("probe"), "")?;
        let name = folder.path().file_name().unwrap_or_default();
        self.folders.push(Folder {
            path: above.join(name),
            made: folder,
            // The first disk is the one of the project, which cannot go away alone.
            disk: (!disk.as_os_str().is_empty()).then(|| disk.to_owned()),
        });
        Ok(self.folders.len().saturating_sub(1))
    }

    /// Moves an empty file into a folder and out again. Only that says for sure whether it works.
    fn probe(&self, root: &Path, above: &Path, folder: usize) -> io::Result<()> {
        let folder = self.folders.get(folder).ok_or(io::ErrorKind::NotFound)?;
        let probe = folder.made.path().join("probe");
        let mut name = folder.path.file_name().unwrap_or_default().to_owned();
        name.push("-probe");
        let there = root.join(above).join(name);
        drop(move_to_free_place(&probe, &there)?);
        let back = move_to_free_place(&there, &probe);
        if back.is_err() {
            drop(fs::remove_file(&there));
        }
        back.map(drop)
    }

    /// Returns a name in our folder for something about a path.
    pub(super) fn at(&self, path: &Path, what: &str) -> io::Result<PathBuf> {
        let spot = self.spots.get(path).ok_or(io::ErrorKind::NotFound)?;
        let folder = self
            .folders
            .get(spot.folder)
            .ok_or(io::ErrorKind::NotFound)?;
        Ok(folder.made.path().join(format!("{}{what}", spot.number)))
    }

    pub(super) fn is_ready(&self, path: &Path) -> bool {
        self.ready.contains(path)
    }

    /// Lists our folders, each with the place of its disk when that is another one.
    pub(super) fn folders(&self) -> impl Iterator<Item = (&Path, Option<&Path>)> {
        let folders = self.folders.iter();
        folders.map(|one| (one.path.as_path(), one.disk.as_deref()))
    }

    /// Lists the paths that change, each at the place of its number.
    pub(super) fn places(&self) -> Vec<PathBuf> {
        let mut places: Vec<_> = self.spots.iter().collect();
        places.sort_by_key(|(_, spot)| spot.number);
        places.into_iter().map(|(path, _)| path.clone()).collect()
    }

    /// Leaves our folders to the note. From then on they can hold files of the user.
    pub(super) fn keep(&mut self) {
        for folder in &mut self.folders {
            folder.made.disable_cleanup(true);
        }
    }

    /// Writes every file that the plan needs, and checks each one. It returns the paths whose content the
    /// store has lost.
    pub(super) fn fill(
        &mut self,
        plan: &mut Plan,
        contents: &Contents,
        work: &Work<'_>,
    ) -> Result<BTreeSet<PathBuf>, RestoreError> {
        let mut without_link = Vec::new();
        let mut damaged = BTreeSet::new();
        let total = u64::try_from(plan.put.len()).ok();
        let make = |(path, put): (&PathBuf, &Put)| {
            let made = self.at(path, "").map_err(cannot);
            let made = made.and_then(|at| make(&at, put, contents, work));
            (path.clone(), made)
        };
        let mut done = 0_u64;
        let mut ready = BTreeSet::new();
        in_threads(plan.put.iter(), work, make, |(path, made)| {
            done = done.saturating_add(1);
            work.tell(Step::Preparing, done, total);
            match made {
                Ok(Made::Ready) => drop(ready.insert(path)),
                Ok(Made::NoLink) => without_link.push(path),
                Err(RestoreError::Before(StoreError::Damaged(_))) => drop(damaged.insert(path)),
                Err(error) => return Err(error),
            }
            Ok::<(), RestoreError>(())
        })?;
        work.check()?;
        self.ready = ready;
        for path in without_link {
            plan.leave(path, WhyKept::NoLinks);
        }
        for folder in &self.folders {
            flush_folder(folder.made.path());
            if let Some(above) = folder.made.path().parent() {
                flush_folder(above);
            }
        }
        Ok(damaged)
    }
}

/// Returns the last folder above a path that is there and no link.
fn nearest(root: &Path, path: &Path) -> PathBuf {
    let mut there = PathBuf::new();
    for part in path.parent().into_iter().flat_map(Path::components) {
        let next = there.join(part);
        let is_real = root
            .join(&next)
            .symlink_metadata()
            .is_ok_and(|found| found.is_dir());
        if !is_real {
            break;
        }
        there = next;
    }
    there
}

/// Returns the highest folder of the project that lies on the same disk without a break.
#[cfg(unix)]
pub(super) fn same_disk(root: &Path, folder: &Path) -> PathBuf {
    use std::os::unix::fs::MetadataExt as _;
    let disk = |path: &Path| root.join(path).metadata().ok().map(|found| found.dev());
    let mut highest = folder;
    while let Some(above) = highest.parent() {
        if disk(above) != disk(folder) {
            break;
        }
        highest = above;
    }
    highest.to_owned()
}

/// Windows connects a disk in a folder with a kind of link, and we follow none.
#[cfg(windows)]
pub(super) fn same_disk(_root: &Path, _folder: &Path) -> PathBuf {
    PathBuf::new()
}

enum Made {
    Ready,
    NoLink,
}

/// Writes the file or link for one path.
fn make(at: &Path, put: &Put, contents: &Contents, work: &Work<'_>) -> Result<Made, RestoreError> {
    match &put.entry {
        Entry::File { hash, rights, .. } => {
            write(at, *hash, contents, work)?;
            finish(at, *rights).map_err(cannot)?;
            Ok(Made::Ready)
        }
        Entry::Link { target, to_folder } => match link(target, *to_folder, at) {
            Ok(()) => Ok(Made::Ready),
            Err(error) if error.kind() == io::ErrorKind::StorageFull => {
                Err(RestoreError::ProjectDiskFull)
            }
            Err(_) => Ok(Made::NoLink),
        },
        // The plan makes folders itself.
        Entry::Folder { .. } => Ok(Made::NoLink),
    }
}

/// Copies a content, and compares it with its hash.
fn write(at: &Path, hash: Hash, contents: &Contents, work: &Work<'_>) -> Result<(), RestoreError> {
    let damaged = || StoreError::Damaged(contents.place(hash));
    let Some(from) = contents.file(hash) else {
        let bytes = contents.bytes(hash)?;
        return fs::write(at, bytes).map_err(cannot);
    };
    // The disk can share the room of a copy, and then this takes no time either.
    match copy_to_new_file(&from, at, || work.goes_on()) {
        Ok(true) => {}
        Ok(false) => return Err(StoreError::Stopped.into()),
        Err(_) if from.symlink_metadata().is_err() => return Err(damaged().into()),
        Err(error) => return Err(cannot(error)),
    }
    let read = Hash::reading(File::open(at).map_err(cannot)?, || work.goes_on());
    match read.map_err(cannot)? {
        None => Err(StoreError::Stopped.into()),
        Some((read, _)) if read == hash => Ok(()),
        Some(_) => Err(damaged().into()),
    }
}

/// Brings a file to the disk, and gives it its rights. On Windows it gets them at its place, because
/// nobody can set the time of a file there that is read-only.
fn finish(at: &Path, rights: Option<Rights>) -> io::Result<()> {
    let file = fs::OpenOptions::new().read(true).write(true).open(at)?;
    flush_file(&file)?;
    drop(file);
    match rights {
        Some(rights) if cfg!(unix) => rights.give(at),
        _ => Ok(()),
    }
}

fn link(target: &Written, to_folder: bool, at: &Path) -> io::Result<()> {
    let target = target.name().ok_or(io::ErrorKind::InvalidFilename)?;
    make_link(Path::new(&target), to_folder, at)
}

#[cfg(unix)]
pub(super) fn make_link(target: &Path, _to_folder: bool, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
pub(super) fn make_link(target: &Path, to_folder: bool, at: &Path) -> io::Result<()> {
    if to_folder {
        std::os::windows::fs::symlink_dir(target, at)
    } else {
        std::os::windows::fs::symlink_file(target, at)
    }
}
