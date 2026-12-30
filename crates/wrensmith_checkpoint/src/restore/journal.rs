// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::scan::{RESTORING, has_real_parents};
use crate::store::{read_json, write_json};
use crate::written::Written;
use crate::{CheckpointId, StoreError};

/// The note about a restore that is going on. It stands in the store, so it survives a crash.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Journal {
    /// The project as it was before the first try.
    pub(super) before: CheckpointId,
    /// Where it goes.
    pub(super) to: CheckpointId,
    /// Our folders in the project, one for each disk.
    folders: Vec<Vec<Written>>,
    /// Which file of the project the numbers in those folders stand for.
    places: Vec<Vec<Written>>,
    /// Whether a file of the project can have changed already.
    pub(super) changes: bool,
}

/// Something in one of our folders after a crash.
#[derive(Debug)]
pub(super) struct Found {
    /// Where it stands now.
    pub(super) at: PathBuf,
    /// Its place in the project.
    pub(super) path: PathBuf,
}

impl Journal {
    pub(super) fn new(before: CheckpointId, to: CheckpointId) -> Self {
        Self {
            before,
            to,
            folders: Vec::new(),
            places: Vec::new(),
            changes: false,
        }
    }

    /// Writes down what the next try uses. The folders of an earlier one are gone by then.
    pub(super) fn begin(&mut self, folders: &[PathBuf], places: &[PathBuf]) {
        self.folders = folders.iter().map(|path| written(path)).collect();
        self.places = places.iter().map(|path| written(path)).collect();
    }

    pub(super) fn open(store: &Path) -> Result<Option<Self>, StoreError> {
        read_json(&place(store))
    }

    pub(super) fn save(&self, store: &Path) -> Result<(), StoreError> {
        write_json(&place(store), self)
    }

    fn remove(store: &Path) -> Result<(), StoreError> {
        let path = place(store);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(StoreError::at(&path, error))
            }
            _ => Ok(()),
        }
    }

    /// Lists the checkpoints that an unfinished restore needs.
    pub(crate) fn needed(store: &Path) -> Result<Vec<CheckpointId>, StoreError> {
        let journal = Self::open(store)?;
        Ok(journal.map_or_else(Vec::new, |journal| vec![journal.before, journal.to]))
    }

    /// Lists the paths of the project that the restore was about.
    pub(super) fn places(&self) -> Vec<PathBuf> {
        self.places.iter().filter_map(|path| read(path)).collect()
    }

    /// Lists what stands in our folders. That can be a file of the user that just made room.
    pub(super) fn left_behind(&self, root: &Path) -> Vec<Found> {
        let mut all = Vec::new();
        for folder in self.folders.iter().filter_map(|path| ours(root, path)) {
            for entry in folder.read_dir().into_iter().flatten().flatten() {
                let name = entry.file_name();
                let number = name.to_str().and_then(|name| name.split('-').next());
                let number = number.and_then(|number| number.parse::<usize>().ok());
                let path = number.and_then(|number| read(self.places.get(number)?));
                if let Some(path) = path {
                    all.push(Found {
                        at: entry.path(),
                        path,
                    });
                }
            }
        }
        all
    }

    /// Removes our folders in the project.
    pub(super) fn remove_folders(&self, root: &Path) {
        for folder in self.folders.iter().filter_map(|path| ours(root, path)) {
            // NOTE: our own design; what stays takes room, is never recorded and does no harm.
            if fs::remove_dir_all(&folder).is_err() {
                tracing::warn!("the folder of a restore stays in the project");
            }
        }
    }

    /// Ends a restore that is whole, or that changed nothing.
    ///
    /// The note goes last, so a crash leaves no folder that nobody knows.
    pub(super) fn close(&mut self, store: &Path, root: &Path) -> Result<(), StoreError> {
        if self.changes {
            self.changes = false;
            self.save(store)?;
        }
        self.remove_folders(root);
        Self::remove(store)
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
