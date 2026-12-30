// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::Marks;

use crate::scan::{RESTORING, has_real_parents};
use crate::store::{read_json, write_json};
use crate::written::Written;
use crate::{CheckpointId, GivenBack, StoreError};

/// The file with the restores that wait for a disk.
const WAITING: &str = "waiting.json";

/// The note about a restore that is going on. It stands in the store, so it survives a crash.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Journal {
    /// The project as it was before the first try.
    pub(super) before: CheckpointId,
    /// Where it goes.
    pub(super) to: CheckpointId,
    /// Each time that somebody tried, because our folders of the earlier ones stay until the end.
    tries: Vec<Try>,
    /// Whether a file of the project can have changed already.
    pub(super) changes: bool,
    /// What got a place in the project again. The last try tells it all, because an earlier one can have
    /// stopped before anybody heard of it.
    #[serde(default)]
    given: Vec<Given>,
}

/// A text that stands in the project again.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Given {
    file: Vec<Written>,
    now: Vec<Written>,
    /// The first checkpoint that has it under that name.
    checkpoint: Option<CheckpointId>,
}

/// What one try uses in the project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Try {
    /// Where this one goes.
    to: CheckpointId,
    /// Our folders in the project, one for each disk.
    folders: Vec<OurFolder>,
    /// Which file of the project the numbers in those folders stand for.
    places: Vec<Vec<Written>>,
}

/// A folder of ours in the project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct OurFolder {
    path: Vec<Written>,
    /// The other disk that it lies on, which somebody can take away.
    disk: Option<Disk>,
    /// Whether this program saw everything in it. Only then it may go. A disk can come back at any
    /// moment, so a folder that is there now can be one that nobody looked into.
    #[serde(skip)]
    is_known: bool,
}

/// A disk that is connected at a folder of the project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Disk {
    at: Vec<Written>,
    /// What tells its top folder apart from any other one that stands there, when the disk keeps that.
    mark: Option<String>,
}

impl OurFolder {
    fn new(root: &Path, path: &Path, disk: Option<&Path>) -> Self {
        Self {
            path: written(path),
            disk: disk.map(|at| Disk {
                at: written(at),
                mark: mark(root, at),
            }),
            // It is new, so it holds only what this program puts there.
            is_known: true,
        }
    }

    /// Says whether it has to stay until its disk is there and somebody looked into it.
    fn has_to_wait(&self, root: &Path) -> bool {
        let can_go = self.is_known && self.disk(root) != DiskNow::Away;
        !can_go && !self.is_gone(root)
    }

    /// Says whether it is gone for good, and not with its disk.
    fn is_gone(&self, root: &Path) -> bool {
        // The disk is there before and after the look, so it did not come back in between.
        self.disk(root) == DiskNow::There
            && ours(root, &self.path).is_none()
            && self.disk(root) == DiskNow::There
    }

    /// Looks for the disk that it lies on.
    fn disk(&self, root: &Path) -> DiskNow {
        let Some(disk) = &self.disk else {
            return DiskNow::There;
        };
        match (&disk.mark, read(&disk.at)) {
            (None, _) => DiskNow::Unknown,
            (mark, Some(at)) if self::mark(root, &at) == *mark => DiskNow::There,
            _ => DiskNow::Away,
        }
    }
}

/// Whether a disk is connected now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DiskNow {
    There,
    Away,
    /// Its mark says too little, so another disk can stand in its place.
    Unknown,
}

/// Returns what tells the disk at a folder apart from any other one.
fn mark(root: &Path, folder: &Path) -> Option<String> {
    let folder = ProjectRoot::open(root.join(folder)).ok()?;
    let marks = Marks::of(&folder);
    marks.folder.filter(|_| marks.is_sure)
}

/// Something in one of our folders after a crash.
#[derive(Debug)]
pub(super) struct Found {
    /// Where it stands now.
    pub(super) at: PathBuf,
    /// Its place in the project.
    pub(super) path: PathBuf,
    /// Where the restore went that left it.
    pub(super) to: CheckpointId,
}

impl Journal {
    pub(super) fn new(before: CheckpointId, to: CheckpointId) -> Self {
        Self {
            before,
            to,
            tries: Vec::new(),
            changes: false,
            given: Vec::new(),
        }
    }

    /// Notes where a text stands again.
    pub(super) fn give(&mut self, file: &Path, now: &Path) {
        self.given.push(Given {
            file: written(file),
            now: written(now),
            checkpoint: None,
        });
    }

    /// Notes which checkpoint has the texts that stand again. Says whether that is news.
    pub(super) fn has_given(&mut self, id: CheckpointId, has: impl Fn(&Path) -> bool) -> bool {
        let mut is_news = false;
        // Somebody can change a file later, so the first checkpoint that has it counts.
        for one in self.given.iter_mut().filter(|one| one.checkpoint.is_none()) {
            if read(&one.now).is_some_and(|now| has(&now)) {
                one.checkpoint = Some(id);
                is_news = true;
            }
        }
        is_news
    }

    /// Lists what stands in the project again since the first try.
    pub(super) fn given(&self) -> Vec<GivenBack> {
        let given = self.given.iter().filter_map(|one| {
            Some(GivenBack {
                file: read(&one.file)?.into(),
                now: read(&one.now)?.into(),
                checkpoint: one.checkpoint,
            })
        });
        given.collect()
    }

    /// Writes down what the next try uses.
    ///
    /// A folder comes with the place of its disk when that is another one.
    pub(super) fn begin<'a>(
        &mut self,
        root: &Path,
        to: CheckpointId,
        folders: impl Iterator<Item = (&'a Path, Option<&'a Path>)>,
        places: &[PathBuf],
    ) {
        let folders = folders.map(|(path, disk)| OurFolder::new(root, path, disk));
        self.tries.push(Try {
            to,
            folders: folders.collect(),
            places: places.iter().map(|path| written(path)).collect(),
        });
    }

    /// Forgets the tries whose folders are gone.
    pub(super) fn forget_gone(&mut self, root: &Path) {
        self.tries.retain(|one| {
            let mut folders = one.folders.iter();
            folders.any(|folder| !folder.is_gone(root))
        });
    }

    /// Takes out the folders that have to wait, with what stands for them.
    fn take_out_waiting(&mut self, root: &Path) -> Self {
        let mut taken = self.clone();
        for (one, left) in taken.tries.iter_mut().zip(&mut self.tries) {
            // A disk can come back in between, so each folder is asked once.
            let folders = std::mem::take(&mut left.folders).into_iter();
            (one.folders, left.folders) = folders.partition(|folder| folder.has_to_wait(root));
        }
        taken.tries.retain(|one| !one.folders.is_empty());
        // This restore tells what it gave back itself.
        taken.given.clear();
        taken
    }

    /// Lists where the disks of our folders belong in the project.
    fn disks(&self) -> BTreeSet<PathBuf> {
        let folders = self.tries.iter().flat_map(|one| &one.folders);
        let disks = folders.filter_map(|folder| read(&folder.disk.as_ref()?.at));
        disks.collect()
    }

    pub(super) fn open(store: &Path) -> Result<Option<Self>, StoreError> {
        read_json(&place(store))
    }

    pub(super) fn save(&self, store: &Path) -> Result<(), StoreError> {
        write_json(&place(store), self)
    }

    /// Lists the checkpoints that an unfinished restore needs, or one that waits for a disk.
    pub(crate) fn needed(store: &Path) -> Result<Vec<CheckpointId>, StoreError> {
        let journals = Self::open(store)?.into_iter().chain(Self::waiting(store)?);
        Ok(journals
            .flat_map(|journal| {
                let given = journal.given.into_iter();
                let given = given.filter_map(|one| one.checkpoint);
                [journal.before, journal.to].into_iter().chain(given)
            })
            .collect())
    }

    /// Lists the restores that ended before we could look into one of our folders on another disk.
    pub(super) fn waiting(store: &Path) -> Result<Vec<Self>, StoreError> {
        Ok(read_json(&store.join(WAITING))?.unwrap_or_default())
    }

    /// Writes them down again as they are, with what they gave back.
    pub(super) fn keep_waiting(waiting: &[Self], store: &Path) -> Result<(), StoreError> {
        write_json(&store.join(WAITING), &waiting)
    }

    /// Cleans up the folders that we looked into, and keeps the rest waiting.
    pub(super) fn wait_on(
        mut waiting: Vec<Self>,
        store: &Path,
        root: &Path,
    ) -> Result<(), StoreError> {
        let unknown = waiting.iter_mut().map(|journal| {
            journal.remove_folders(root);
            journal.take_out_waiting(root)
        });
        let unknown: Vec<Self> = unknown
            .filter(|journal| !journal.tries.is_empty())
            .collect();
        if unknown.is_empty() {
            return remove(&store.join(WAITING));
        }
        write_json(&store.join(WAITING), &unknown)
    }

    /// Lists the paths of the project that the restore was about.
    pub(super) fn places(&self) -> Vec<PathBuf> {
        let places = self.tries.iter().flat_map(|one| &one.places);
        places.filter_map(|path| read(path)).collect()
    }

    /// Lists what stands in our folders. That can be a file of the user that just made room.
    pub(super) fn left_behind(&mut self, root: &Path) -> Vec<Found> {
        let mut all = Vec::new();
        for one in &mut self.tries {
            for folder in &mut one.folders {
                let names = ours(root, &folder.path).map(|full| names_in(&full));
                // One that we cannot read as a whole stays.
                let Some(Ok(names)) = names else { continue };
                folder.is_known = true;
                all.extend(names.into_iter().filter_map(|at| {
                    let number = at.file_name()?.to_str()?.split('-').next()?;
                    let place = one.places.get(number.parse::<usize>().ok()?)?;
                    Some(Found {
                        path: read(place)?,
                        at,
                        to: one.to,
                    })
                }));
            }
        }
        all
    }

    /// Removes our folders in the project that we looked into.
    fn remove_folders(&self, root: &Path) {
        let folders = self.tries.iter().flat_map(|one| &one.folders);
        let known = folders.filter(|folder| folder.is_known);
        for folder in known.filter_map(|folder| ours(root, &folder.path)) {
            // NOTE: our own design; what stays takes room, is never recorded and does no harm.
            if fs::remove_dir_all(&folder).is_err() {
                tracing::warn!("the folder of a restore stays in the project");
            }
        }
    }

    /// Ends a restore that is whole, and says for which disks something waits.
    ///
    /// A folder that we did not look into can hold a file of the user, so it stays and waits, whether its
    /// disk is there or not. That is written down first, so a crash forgets no folder.
    pub(super) fn close(
        &mut self,
        store: &Path,
        root: &Path,
    ) -> Result<BTreeSet<PathBuf>, StoreError> {
        let unknown = self.take_out_waiting(root);
        if !unknown.tries.is_empty() {
            let mut waiting = Self::waiting(store)?;
            // It is there already when the last time stopped just after this.
            if !waiting.contains(&unknown) {
                waiting.push(unknown.clone());
                write_json(&store.join(WAITING), &waiting)?;
            }
        }
        if self.changes {
            self.changes = false;
            self.save(store)?;
        }
        self.clean_up(store, root)?;
        Ok(unknown.disks())
    }

    /// Takes away what a restore left that changed nothing, or that is whole.
    ///
    /// The note goes last, so a crash leaves no folder that nobody knows. Nothing of the user is in them.
    pub(super) fn clean_up(&mut self, store: &Path, root: &Path) -> Result<(), StoreError> {
        for folder in self.tries.iter_mut().flat_map(|one| &mut one.folders) {
            folder.is_known = true;
        }
        self.remove_folders(root);
        remove(&place(store))
    }
}

fn names_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let names = folder.read_dir()?;
    names.map(|entry| entry.map(|entry| entry.path())).collect()
}

fn remove(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(StoreError::at(path, error)),
        _ => Ok(()),
    }
}

/// Returns a folder of ours that is there, and nothing else.
fn ours(root: &Path, path: &[Written]) -> Option<PathBuf> {
    let path = read(path)?;
    let is_ours = path.file_name()?.to_str()?.starts_with(RESTORING);
    let full = root.join(&path);
    let is_real =
        has_real_parents(root, &path) && full.symlink_metadata().is_ok_and(|found| found.is_dir());
    (is_ours && is_real).then_some(full)
}

fn written(path: &Path) -> Vec<Written> {
    path.iter().map(Written::from).collect()
}

/// Reads a path back, and refuses one that leaves the project.
fn read(path: &[Written]) -> Option<PathBuf> {
    let path: PathBuf = path.iter().map(Written::name).collect::<Option<_>>()?;
    let is_inside = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    is_inside.then_some(path)
}

fn place(store: &Path) -> PathBuf {
    store.join("restoring.json")
}
