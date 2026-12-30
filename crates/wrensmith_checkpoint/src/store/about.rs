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
    /// Whether no other folder can have that number. Two disks with FAT or exFAT have the same one for
    /// their first folder. It says this about the project now, and nothing about the past.
    #[serde(skip)]
    is_sure: bool,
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
            is_sure: marks.is_sure,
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
        let is_number = self.number.is_some() && self.number == now.number;
        if is_number && now.is_sure {
            return Some(Match::Same);
        }
        // Another project took the place of this one.
        if self.id.is_some() && now.id.is_some() && self.id != now.id {
            return None;
        }
        if self.folder == now.folder {
            return Some(Match::Perhaps(OldPlace::ThisFolder));
        }
        let is_id = self.id.is_some() && self.id == now.id;
        if !is_id && !is_number {
            return None;
        }
        Some(Match::Perhaps(self.old_place()?))
    }

    /// Looks what stands in the place of this project. Nothing comes back when it is still there, so
    /// the one with the same id is a copy.
    fn old_place(&self) -> Option<OldPlace> {
        let folder = self.folder()?;
        if folder.symlink_metadata().is_ok() {
            let marks = Marks::of(&ProjectRoot::open(&folder).ok()?);
            let is_still_there = marks.is_sure && marks.folder == self.number;
            return (!is_still_there).then_some(OldPlace::AnotherFolder);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn about(folder: &str, number: Option<&str>, id: Option<&str>, is_sure: bool) -> About {
        About {
            version: VERSION,
            folder: Path::new(folder).as_os_str().into(),
            number: number.map(ToOwned::to_owned),
            id: id.map(ToOwned::to_owned),
            is_sure,
            last: 0,
            is_set_aside: false,
        }
    }

    /// The first folder of each disk with exFAT has the mark `5-0`.
    #[test]
    fn a_mark_that_many_disks_have_is_only_a_question() {
        let one = about("/none/one", Some("5-0"), Some("1"), false);
        let there = Some(Match::Perhaps(OldPlace::ThisFolder));
        let elsewhere = Some(Match::Perhaps(OldPlace::NotConnected));
        for (folder, id, expected) in [
            ("/none/one", Some("1"), there),
            ("/none/one", None, there),
            ("/none/one", Some("2"), None),
            ("/none/two", Some("1"), elsewhere),
            ("/none/two", None, elsewhere),
            ("/none/two", Some("2"), None),
        ] {
            let now = about(folder, Some("5-0"), id, false);
            assert_eq!(one.matches(&now), expected, "{folder} {id:?}");
        }
    }

    #[test]
    fn a_folder_without_a_mark_is_only_a_question() {
        let now = about("/none/one", None, None, false);
        let expected = Some(Match::Perhaps(OldPlace::ThisFolder));
        assert_eq!(now.matches(&now), expected);
    }

    #[test]
    fn a_mark_that_only_one_folder_has_is_enough() {
        let one = about("/none/one", Some("7-9"), Some("1"), true);
        let now = about("/none/two", Some("7-9"), Some("2"), true);
        assert_eq!(one.matches(&now), Some(Match::Same));
    }
}
