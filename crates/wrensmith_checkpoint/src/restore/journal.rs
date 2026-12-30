// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::scan::RESTORING;
use crate::store::{read_json, write_json};
use crate::{CheckpointId, StoreError};

/// The note about a restore that is going on. It stands in the store, so it survives a crash.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Journal {
    /// The project as it was before the first try.
    pub(super) before: CheckpointId,
    /// Where it goes.
    pub(super) to: CheckpointId,
    /// The names of our folders in the project, one for each try.
    folders: Vec<String>,
    /// Whether a file of the project can have changed already.
    pub(super) changes: bool,
}

impl Journal {
    pub(super) fn new(before: CheckpointId, to: CheckpointId) -> Self {
        Self {
            before,
            to,
            folders: Vec::new(),
            changes: false,
        }
    }

    pub(super) fn add_folder(&mut self, name: String) {
        self.folders.push(name);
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

    /// Ends a restore that is whole, or that changed nothing.
    ///
    /// The note goes last, so a crash leaves no folder that nobody knows.
    pub(super) fn close(&mut self, store: &Path, root: &Path) -> Result<(), StoreError> {
        if self.changes {
            self.changes = false;
            self.save(store)?;
        }
        for name in &self.folders {
            remove_folder(root, name);
        }
        Self::remove(store)
    }
}

/// Removes a folder of ours in the project, and nothing else.
fn remove_folder(root: &Path, name: &str) {
    let is_ours = name.starts_with(RESTORING) && Path::new(name).components().count() == 1;
    let folder = root.join(name);
    let is_real = folder.symlink_metadata().is_ok_and(|found| found.is_dir());
    // NOTE: our own design; what stays takes room, is never recorded and does no harm.
    if is_ours && is_real && fs::remove_dir_all(&folder).is_err() {
        tracing::warn!("the folder of a restore stays in the project");
    }
}

fn place(store: &Path) -> PathBuf {
    store.join("restoring.json")
}
