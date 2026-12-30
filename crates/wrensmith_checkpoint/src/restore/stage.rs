// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::flush_file;

use super::plan::{Plan, Put, WhyKept};
use crate::contents::{Contents, Hash};
use crate::listing::Entry;
use crate::work::{Step, in_threads};
use crate::written::Written;
use crate::{RestoreError, StoreError, Work};

/// The earlier files, whole and on the disk of the project, before anything changes there.
#[derive(Debug)]
pub(super) struct Stage {
    folder: PathBuf,
    /// Where the file for each path stands.
    pub(super) ready: BTreeMap<PathBuf, PathBuf>,
}

/// Turns an error of the disk of the project into words. Nothing has changed there yet.
pub(super) fn cannot(source: io::Error) -> RestoreError {
    if source.kind() == io::ErrorKind::StorageFull {
        RestoreError::ProjectDiskFull
    } else {
        RestoreError::Prepare(source)
    }
}

impl Stage {
    pub(super) fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            ready: BTreeMap::new(),
        }
    }

    /// Writes every file that the plan needs, and checks each one.
    pub(super) fn fill(
        &mut self,
        root: &Path,
        plan: &mut Plan,
        contents: &Contents,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<(), RestoreError> {
        // Git shows these files otherwise in a project that does not ignore them.
        fs::write(self.folder.join(".gitignore"), "*\n").map_err(cannot)?;
        let usual = usual_permissions(&self.folder).map_err(cannot)?;
        let mut without_link = Vec::new();
        let total = u64::try_from(plan.put.len()).ok();
        let folder = &self.folder;
        let make = |(place, (path, put)): (usize, (&PathBuf, &Put))| {
            let at = folder.join(place.to_string());
            let made = make(&at, root, path, put, contents, &usual, now, work);
            (path.clone(), at, made)
        };
        let mut done = 0_u64;
        in_threads(
            plan.put.iter().enumerate(),
            work,
            make,
            |(path, at, made)| {
                done = done.saturating_add(1);
                work.tell(Step::Preparing, done, total);
                match made? {
                    Made::Ready => {
                        self.ready.insert(path, at);
                    }
                    Made::NoLink => without_link.push(path),
                }
                Ok::<(), RestoreError>(())
            },
        )?;
        work.check()?;
        for path in without_link {
            plan.put.remove(&path);
            // What stands there now stays too.
            plan.remove.remove(&path);
            plan.kept.push((path, WhyKept::NoLinks));
        }
        Ok(())
    }
}

enum Made {
    Ready,
    NoLink,
}

/// Writes the file or link for one path.
#[expect(clippy::too_many_arguments, reason = "it is the inside of a loop")]
fn make(
    at: &Path,
    root: &Path,
    path: &Path,
    put: &Put,
    contents: &Contents,
    usual: &Permissions,
    now: SystemTime,
    work: &Work<'_>,
) -> Result<Made, RestoreError> {
    match &put.entry {
        Entry::File {
            hash, executable, ..
        } => {
            write(at, *hash, contents, work)?;
            // Who may read the file stays as it is, and only the right to run it comes back.
            let present = put
                .replaces
                .and_then(|_| root.join(path).metadata().ok())
                .map_or_else(|| usual.clone(), |found| found.permissions());
            finish(at, &present, *executable, now).map_err(cannot)?;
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
        Entry::Folder => Ok(Made::NoLink),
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
    match fs::copy(&from, at) {
        Ok(_) => {}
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

/// Asks the system what a new file gets, because a copy has the permissions of our store.
fn usual_permissions(folder: &Path) -> io::Result<Permissions> {
    let path = folder.join("new");
    let mut file = File::create_new(&path)?;
    file.write_all(b"\n")?;
    let permissions = file.metadata()?.permissions();
    drop(file);
    fs::remove_file(&path)?;
    Ok(permissions)
}

fn finish(
    at: &Path,
    permissions: &Permissions,
    executable: bool,
    now: SystemTime,
) -> io::Result<()> {
    let file = fs::OpenOptions::new().read(true).write(true).open(at)?;
    // Cargo builds a file again only when it is newer than the last build.
    file.set_modified(now)?;
    flush_file(&file)?;
    drop(file);
    set_permissions(at, permissions, executable)
}

#[cfg(unix)]
fn set_permissions(at: &Path, permissions: &Permissions, executable: bool) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = permissions.mode() & 0o777;
    // Whoever may read the file may run it too, as with `chmod +x`.
    let mode = if executable {
        mode | 0o100 | ((mode & 0o444) >> 2)
    } else {
        mode & !0o111
    };
    fs::set_permissions(at, Permissions::from_mode(mode))
}

#[cfg(windows)]
fn set_permissions(at: &Path, permissions: &Permissions, _executable: bool) -> io::Result<()> {
    fs::set_permissions(at, permissions.clone())
}

fn link(target: &Written, to_folder: bool, at: &Path) -> io::Result<()> {
    let target = target.name().ok_or(io::ErrorKind::InvalidFilename)?;
    make_link(Path::new(&target), to_folder, at)
}

#[cfg(unix)]
fn make_link(target: &Path, _to_folder: bool, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn make_link(target: &Path, to_folder: bool, at: &Path) -> io::Result<()> {
    if to_folder {
        std::os::windows::fs::symlink_dir(target, at)
    } else {
        std::os::windows::fs::symlink_file(target, at)
    }
}

/// Copies a file that is ready to a folder on another disk, which is connected inside the project.
pub(super) fn copy_beside(from: &Path, target: &Path) -> io::Result<PathBuf> {
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(".wrensmith-tmp");
    let beside = target.with_file_name(name);
    let mut bytes = File::open(from)?;
    let mut copy = File::create(&beside)?;
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        let read = bytes.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        copy.write_all(buffer.get(..read).unwrap_or_default())?;
    }
    flush_file(&copy)?;
    drop(copy);
    fs::set_permissions(&beside, from.metadata()?.permissions())?;
    Ok(beside)
}
