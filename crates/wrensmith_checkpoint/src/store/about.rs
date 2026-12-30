// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::Marks;

use super::json;
use crate::StoreError;
use crate::written::Written;

/// The file in a store that says which project it belongs to.
const FILE: &str = "project.json";

const VERSION: u32 = 1;

/// Which project a store belongs to.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct About {
    version: u32,
    /// The folder of the project, as it was last seen.
    folder: Written,
    /// The number of that folder on its disk.
    number: Option<String>,
    id: Option<String>,
    /// The number of the last checkpoint, so that none gets the number of a deleted one.
    pub(super) last: u64,
}

/// How sure we are that a store belongs to a project. The last one is the best.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Match {
    /// The project came from another disk, and its old place is empty.
    Id,
    /// Something stands at the same place, for example a new clone.
    Place,
    /// It is the same folder on the disk, perhaps with another name.
    Folder,
}

impl About {
    pub(super) fn new(root: &ProjectRoot) -> Self {
        let marks = Marks::of(root);
        Self {
            version: VERSION,
            folder: root.folder().as_os_str().into(),
            number: marks.folder,
            id: marks.id,
            last: 0,
        }
    }

    pub(super) fn open(store: &Path) -> Result<Option<Self>, StoreError> {
        let path = store.join(FILE);
        let about: Option<Self> = json::read(&path)?;
        match about {
            Some(about) if about.version > VERSION => Err(StoreError::TooNew(path)),
            about => Ok(about),
        }
    }

    pub(super) fn save(&self, store: &Path) -> Result<(), StoreError> {
        json::write(&store.join(FILE), self)
    }

    pub(super) fn folder(&self) -> Option<PathBuf> {
        self.folder.name().map(PathBuf::from)
    }

    /// Says whether this belongs to the project, given what we know about it now.
    pub(super) fn matches(&self, now: &Self) -> Option<Match> {
        // Another project took the place of this one, or a copy has the same id beside it.
        let is_other = self.id.is_some() && now.id.is_some() && self.id != now.id;
        if self.number.is_some() && self.number == now.number {
            return Some(Match::Folder);
        }
        if self.folder == now.folder {
            return (!is_other).then_some(Match::Place);
        }
        let is_gone = self
            .folder()
            .is_some_and(|folder| folder.symlink_metadata().is_err());
        (is_gone && self.id.is_some() && self.id == now.id).then_some(Match::Id)
    }

    /// Takes over where the project is now. Says whether that is news.
    pub(super) fn follow(&mut self, now: Self) -> bool {
        let id = now.id.or_else(|| self.id.clone());
        let is_new = self.folder != now.folder || self.number != now.number || self.id != id;
        self.folder = now.folder;
        self.number = now.number;
        self.id = id;
        is_new
    }
}

/// Takes the project away from a store that is about to be deleted.
pub(super) fn remove(store: &Path) -> Result<(), StoreError> {
    let path = store.join(FILE);
    std::fs::remove_file(&path).map_err(|source| StoreError::at(&path, source))
}
