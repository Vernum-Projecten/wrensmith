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
use crate::{CheckpointId, StoreError};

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
}

/// A disk that is connected at a folder of the project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Disk {
    at: Vec<Written>,
    /// What tells its top folder apart from the one that stands there without it.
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
        }
    }

    /// Says whether it is gone with its disk, and not for good.
    fn is_away(&self, root: &Path) -> bool {
        let is_there = ours(root, &self.path).is_some();
        let disk = self.disk.as_ref().filter(|_| !is_there);
        disk.is_some_and(|disk| read(&disk.at).is_none_or(|at| mark(root, &at) != disk.mark))
    }
}

fn mark(root: &Path, folder: &Path) -> Option<String> {
    let folder = ProjectRoot::open(root.join(folder)).ok()?;
    Marks::of(&folder).folder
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
        }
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
            folders.any(|folder| ours(root, &folder.path).is_some() || folder.is_away(root))
        });
    }

    /// Keeps only what lies on disks that are not connected.
    pub(super) fn away(&self, root: &Path) -> Self {
        let mut away = self.clone();
        for one in &mut away.tries {
            one.folders.retain(|folder| folder.is_away(root));
        }
        away.tries.retain(|one| !one.folders.is_empty());
        away
    }

    /// Lists where the disks of our folders belong in the project.
    pub(super) fn disks(&self) -> BTreeSet<PathBuf> {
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
            .flat_map(|journal| [journal.before, journal.to])
            .collect())
    }

    /// Lists the restores that ended while a disk with one of our folders was not connected.
    pub(super) fn waiting(store: &Path) -> Result<Vec<Self>, StoreError> {
        Ok(read_json(&store.join(WAITING))?.unwrap_or_default())
    }

    /// Cleans up what is connected again, and keeps the rest waiting.
    pub(super) fn wait_on(waiting: &[Self], store: &Path, root: &Path) -> Result<(), StoreError> {
        for journal in waiting {
            journal.remove_folders(root);
        }
        let away = waiting.iter().map(|journal| journal.away(root));
        let away: Vec<Self> = away.filter(|journal| !journal.tries.is_empty()).collect();
        if away.is_empty() {
            return remove(&store.join(WAITING));
        }
        write_json(&store.join(WAITING), &away)
    }

    /// Lists the paths of the project that the restore was about.
    pub(super) fn places(&self) -> Vec<PathBuf> {
        let places = self.tries.iter().flat_map(|one| &one.places);
        places.filter_map(|path| read(path)).collect()
    }

    /// Lists what stands in our folders. That can be a file of the user that just made room.
    pub(super) fn left_behind(&self, root: &Path) -> Vec<Found> {
        let mut all = Vec::new();
        let tries = self.tries.iter().flat_map(|one| {
            let folders = one.folders.iter();
            let folders = folders.filter_map(|folder| ours(root, &folder.path));
            folders.map(move |folder| (one, folder))
        });
        for (one, folder) in tries {
            for entry in folder.read_dir().into_iter().flatten().flatten() {
                let name = entry.file_name();
                let number = name.to_str().and_then(|name| name.split('-').next());
                let number = number.and_then(|number| number.parse::<usize>().ok());
                let path = number.and_then(|number| read(one.places.get(number)?));
                if let Some(path) = path {
                    all.push(Found {
                        at: entry.path(),
                        path,
                        to: one.to,
                    });
                }
            }
        }
        all
    }

    /// Removes our folders in the project.
    fn remove_folders(&self, root: &Path) {
        let folders = self.tries.iter().flat_map(|one| &one.folders);
        for folder in folders.filter_map(|folder| ours(root, &folder.path)) {
            // NOTE: our own design; what stays takes room, is never recorded and does no harm.
            if fs::remove_dir_all(&folder).is_err() {
                tracing::warn!("the folder of a restore stays in the project");
            }
        }
    }

    /// Ends a restore that is whole, or that changed nothing.
    ///
    /// The note goes last, so a crash leaves no folder that nobody knows. What lies on a disk that is not
    /// connected can be a file of the user, so it waits for that disk.
    pub(super) fn close(&mut self, store: &Path, root: &Path) -> Result<(), StoreError> {
        if self.changes {
            self.changes = false;
            self.save(store)?;
        }
        self.remove_folders(root);
        let away = self.away(root);
        if !away.tries.is_empty() {
            let mut waiting = Self::waiting(store)?;
            // It is there already when the last time stopped just after this.
            if !waiting.contains(&away) {
                waiting.push(away);
                write_json(&store.join(WAITING), &waiting)?;
            }
        }
        remove(&place(store))
    }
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
