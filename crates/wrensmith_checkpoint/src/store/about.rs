// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::{Marks, is_on_the_disk_of};

use super::all::InUse;
use super::json;
use crate::StoreError;
use crate::written::Written;

/// The file in a store that says which project it belongs to.
pub(super) const FILE: &str = "project.json";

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
    /// their first folder. In a store it says this about the moment when the project was last open.
    #[serde(default)]
    pub(super) is_sure: bool,
    /// The number of the last checkpoint, so that none gets the number of a deleted one.
    pub(super) last: u64,
    /// Whether the project uses another store, so that this one only counts when somebody chooses it.
    #[serde(default)]
    is_set_aside: bool,
    /// The stores of which the user said that they belong to another project.
    #[serde(default)]
    pub(super) refused: BTreeSet<String>,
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
            refused: BTreeSet::new(),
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
        let is_number = self.number.is_some() && self.number == now.number && now.is_sure;
        let has_other_id = self.id.is_some() && now.id.is_some() && self.id != now.id;
        // Another project took the place of this one.
        if has_other_id && !is_number {
            return None;
        }
        let is_place = self.folder == now.folder;
        // A disk without sure numbers says nothing, so then only a person knows.
        let is_id = self.id.is_some() && self.id == now.id;
        let has_mark = self.number.is_some() && self.number == now.number;
        if !is_place && !is_id && !has_mark && !self.is_gone_with_this_name(now) {
            return None;
        }
        let old_place = if is_place {
            OldPlace::ThisFolder
        } else {
            self.old_place()?
        };
        // A copy of a whole disk has the same numbers. Such a one is connected somewhere else.
        if is_number && !has_other_id && (is_place || self.was_on_the_disk_of(now)) {
            return Some(Match::Same);
        }
        Some(Match::Perhaps(old_place))
    }

    /// Says whether nothing stands in the place of this project any more, and the one now has its name.
    ///
    /// Without an id nothing else is left of a project that somebody copied to a new computer, or whose disk
    /// makes up new numbers each time.
    fn is_gone_with_this_name(&self, now: &Self) -> bool {
        let folders = self.folder().zip(now.folder());
        folders.is_some_and(|(before, now)| {
            before.file_name() == now.file_name() && before.symlink_metadata().is_err()
        })
    }

    fn was_on_the_disk_of(&self, now: &Self) -> bool {
        let folders = self.folder().zip(now.folder());
        folders.is_some_and(|(before, now)| {
            ProjectRoot::open(&now).is_ok_and(|now| is_on_the_disk_of(&before, &now))
        })
    }

    /// Says whether a store without a checkpoint can serve the project, without a question.
    ///
    /// Only the same place counts, because two projects would otherwise share it from then on.
    pub(super) fn is_for(&self, now: &Self) -> bool {
        self.folder == now.folder
            && (self.number == now.number || !(self.is_sure || now.is_sure))
            && self.matches(now).is_some()
    }

    /// Says whether the project can go on in this store, because nothing says that it is another one.
    ///
    /// Otherwise it gets a copy. The answer of a person can be wrong, and the first project would then lose
    /// its checkpoints as soon as this one cleans up.
    pub(super) fn is_own(&self, now: &Self) -> bool {
        self.fits(now) == Some(Match::Same) || (self.id == now.id && self.is_for(now))
    }

    /// Looks what stands in the place of this project. Nothing comes back when it is still there, so
    /// the one with the same id or number is a copy.
    fn old_place(&self) -> Option<OldPlace> {
        let folder = self.folder()?;
        if folder.symlink_metadata().is_ok() {
            return (!self.is_still_there(&folder)).then_some(OldPlace::AnotherFolder);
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

    fn is_still_there(&self, folder: &Path) -> bool {
        ProjectRoot::open(folder).is_ok_and(|root| {
            let marks = Marks::of(&root);
            marks.is_sure && marks.folder == self.number
        })
    }

    /// Says whether its project still stands in its place and uses this store.
    pub(super) fn is_in_use(&self) -> InUse {
        if self.is_set_aside {
            return InUse::No;
        }
        let Some(folder) = self.folder() else {
            return InUse::Unknown;
        };
        match self.old_place() {
            None => InUse::Yes,
            Some(OldPlace::Gone) => InUse::No,
            // Only a mark that no other folder has tells which one stands there.
            Some(OldPlace::AnotherFolder)
                if ProjectRoot::open(&folder).is_ok_and(|root| Marks::of(&root).is_sure) =>
            {
                InUse::No
            }
            Some(_) => InUse::Unknown,
        }
    }

    /// Says whether this is still the store of the project that opened it with this number.
    pub(super) fn is_used_by(&self, number: Option<&str>) -> bool {
        !self.is_set_aside && self.is_number(number)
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
            || self.is_sure != now.is_sure
            || self.is_set_aside;
        self.is_set_aside = false;
        self.folder = now.folder;
        self.number = now.number;
        self.is_sure = now.is_sure;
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
    match std::fs::remove_file(&path) {
        // A damaged store can have lost it already.
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(StoreError::at(&path, error)),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test may fail with an assertion or with an error"
)]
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
            refused: BTreeSet::new(),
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

    /// A new computer, a copy, and a disk to which Linux gives new numbers each time.
    #[test]
    fn a_project_with_a_new_mark_and_its_old_name_is_a_question() {
        let one = about("/none/one/game", Some("5-9"), None, false);
        for (folder, is_sure, expected) in [
            ("/none/two/game", false, true),
            ("/none/two/game", true, true),
            ("/none/two/other", false, false),
            ("/none/two/other", true, false),
        ] {
            let now = about(folder, Some("6-9"), None, is_sure);
            let question = Some(Match::Perhaps(OldPlace::NotConnected));
            let expected = question.filter(|_| expected);
            assert_eq!(one.matches(&now), expected, "{folder} {is_sure}");
        }
        let one = about("/none/one/game", Some("5-9"), Some("1"), false);
        let now = about("/none/two/game", Some("6-9"), Some("2"), false);
        assert_eq!(one.matches(&now), None);
    }

    #[test]
    fn a_folder_without_a_mark_is_only_a_question() {
        let now = about("/none/one", None, None, false);
        let expected = Some(Match::Perhaps(OldPlace::ThisFolder));
        assert_eq!(now.matches(&now), expected);
    }

    #[test]
    fn a_mark_that_only_one_folder_has_is_enough() -> std::io::Result<()> {
        let around = tempfile::tempdir()?;
        let folder = |name: &str| around.path().join(name).to_string_lossy().into_owned();
        std::fs::create_dir_all(folder("two"))?;
        let one = about(&folder("one"), Some("7-9"), Some("1"), true);
        for (place, id, expected) in [
            ("one", Some("1"), Match::Same),
            // It moved on its disk.
            ("two", Some("1"), Match::Same),
            ("two", None, Match::Same),
            // Two ids are never the same project without a question.
            ("one", Some("2"), Match::Perhaps(OldPlace::ThisFolder)),
            ("two", Some("2"), Match::Perhaps(OldPlace::Gone)),
        ] {
            let now = about(&folder(place), Some("7-9"), id, true);
            assert_eq!(one.matches(&now), Some(expected), "{place} {id:?}");
            assert_eq!(one.is_own(&now), expected == Match::Same, "{place} {id:?}");
        }
        Ok(())
    }

    /// The answer that it is the same project can be wrong, and then the first one keeps its store.
    #[test]
    fn a_project_goes_on_only_where_nothing_speaks_against_it() {
        let fat = about("/none/one", Some("5-0"), Some("1"), false);
        let usual = about("/none/one", Some("5-0-disk"), Some("1"), true);
        for (store, folder, number, id, is_sure, expected) in [
            (&fat, "/none/one", "5-0", Some("1"), false, true),
            // Linux makes up such numbers anew.
            (&fat, "/none/one", "6-0", Some("1"), false, true),
            (&fat, "/none/one", "5-0", None, false, false),
            (&fat, "/none/two", "5-0", Some("1"), false, false),
            // Another disk stands in the place of the first one.
            (&fat, "/none/one", "5-0-disk", Some("1"), true, false),
            (&usual, "/none/one", "5-0", Some("1"), false, false),
            (&usual, "/none/one", "6-9-disk", Some("1"), true, false),
        ] {
            let now = about(folder, Some(number), id, is_sure);
            let is_own = store.is_own(&now);
            assert_eq!(is_own, expected, "{folder} {number} {id:?} {is_sure}");
        }
    }

    /// The folder is on a disk with FAT now, so a new number says nothing any more.
    #[test]
    fn a_store_follows_the_kind_of_the_disk() {
        let mut store = about("/none/one", Some("5-0-disk"), None, true);
        let fat = |number| about("/none/one", Some(number), None, false);
        assert!(store.follow(fat("5-0")));
        assert!(store.is_own(&fat("6-0")));
        assert!(!store.follow(fat("5-0")), "it is no news");
    }

    /// Two projects that are open would share it from then on.
    #[test]
    fn a_store_without_a_checkpoint_serves_its_own_place_only() {
        let one = about("/none/one", Some("5-0"), None, false);
        for (folder, number, is_sure, expected) in [
            ("/none/one", "5-0", false, true),
            // Linux makes up such numbers anew.
            ("/none/one", "6-0", false, true),
            ("/none/one", "6-9", true, false),
            ("/none/two", "5-0", false, false),
        ] {
            let now = about(folder, Some(number), None, is_sure);
            assert_eq!(one.is_for(&now), expected, "{folder} {number}");
        }
    }
}
