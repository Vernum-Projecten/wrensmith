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
    /// Whether the project uses another store, so that this one only counts when somebody chooses it.
    #[serde(default)]
    is_set_aside: bool,
}

/// How a store fits a project.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Match {
    /// It is the same folder on the disk, perhaps with another name.
    Same,
    /// It can be the same project, and only a person knows. For example a new clone in the old place,
    /// or a folder that came from another disk.
    Perhaps(OldPlace),
}

/// What stands where a project was when it was last open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum OldPlace {
    /// The folder that is opened now, and it is another one than before.
    ThisFolder,
    /// Another folder, so the first one moved or was deleted.
    AnotherFolder,
    /// Nothing, although the folder above it is there.
    Gone,
    /// The folder above it is not there either. Its disk is possibly not connected.
    NotConnected,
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
            is_set_aside: false,
        }
    }

    pub(super) fn open(store: &Path) -> Result<Option<Self>, StoreError> {
        let path = place(store);
        let about: Option<Self> = json::read(&path)?;
        match about {
            Some(about) if about.version > VERSION => Err(StoreError::TooNew(path)),
            about => Ok(about),
        }
    }

    pub(super) fn save(&self, store: &Path) -> Result<(), StoreError> {
        json::write(&place(store), self)
    }

    pub(super) fn folder(&self) -> Option<PathBuf> {
        self.folder.name().map(PathBuf::from)
    }

    /// Says whether this belongs to the project, given what we know about it now.
    pub(super) fn matches(&self, now: &Self) -> Option<Match> {
        match self.fits(now) {
            Some(Match::Same) if self.is_set_aside => Some(Match::Perhaps(OldPlace::ThisFolder)),
            fits => fits,
        }
    }

    fn fits(&self, now: &Self) -> Option<Match> {
        if self.number.is_some() && self.number == now.number {
            return Some(Match::Same);
        }
        // Another project took the place of this one.
        let is_other = self.id.is_some() && now.id.is_some() && self.id != now.id;
        if self.folder == now.folder {
            // A disk that tells no numbers leaves only the place.
            if !is_other && self.number.is_none() && now.number.is_none() {
                return Some(Match::Same);
            }
            return (!is_other).then_some(Match::Perhaps(OldPlace::ThisFolder));
        }
        if self.id.is_none() || self.id != now.id {
            return None;
        }
        let old = self.old_place()?;
        Some(Match::Perhaps(old))
    }

    /// Looks what stands in the place of this project. Nothing comes back when it is still there, so
    /// the one with the same id is a copy.
    fn old_place(&self) -> Option<OldPlace> {
        let folder = self.folder()?;
        if folder.symlink_metadata().is_ok() {
            let number = ProjectRoot::open(&folder).ok()?;
            let number = Marks::of(&number).folder;
            return (number != self.number).then_some(OldPlace::AnotherFolder);
        }
        let is_there = folder
            .parent()
            .is_some_and(|above| above.symlink_metadata().is_ok());
        Some(if is_there {
            OldPlace::Gone
        } else {
            OldPlace::NotConnected
        })
    }

    pub(super) fn is_number(&self, number: Option<&str>) -> bool {
        self.number.as_deref() == number
    }

    pub(super) fn number(&self) -> Option<String> {
        self.number.clone()
    }

    /// Notes that the project uses another store.
    pub(super) const fn set_aside(&mut self) {
        self.is_set_aside = true;
    }

    /// Takes over where the project is now. Says whether that is news.
    pub(super) fn follow(&mut self, now: Self) -> bool {
        let id = now.id.or_else(|| self.id.clone());
        let is_new = self.folder != now.folder
            || self.number != now.number
            || self.id != id
            || self.is_set_aside;
        self.is_set_aside = false;
        self.folder = now.folder;
        self.number = now.number;
        self.id = id;
        is_new
    }
}

/// Returns the file that says which project a store belongs to.
pub(super) fn place(store: &Path) -> PathBuf {
    store.join(FILE)
}

/// Takes the project away from a store that is about to be deleted.
pub(super) fn remove(store: &Path) -> Result<(), StoreError> {
    let path = place(store);
    std::fs::remove_file(&path).map_err(|source| StoreError::at(&path, source))
}
