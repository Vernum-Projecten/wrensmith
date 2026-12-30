// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells a folder apart from another one in its place. It uses nothing else of this crate, so that a small
//! process can have it alone.

mod identity;

use std::fs::File;
use std::path::Path;
use std::{fmt, fs, io};

use serde::{Deserialize, Serialize};

/// Stands before the part about the disk. No number has it.
const DISK: char = '@';

/// No mark that the app makes is longer.
const LONGEST: usize = 200;

/// Tells the folder that the user trusted apart from another one that takes its place.
///
/// It can go to another process of the app, which compares it with [`FolderMark::fits`] before it opens or writes a file.
/// On the way it is a text that names no folder, with the same form on every system. A malformed one is an
/// error. Its [`Debug`](fmt::Debug) form does not show it.
///
/// On most disks it is the number of the folder with the moment when it was made. FAT and exFAT number
/// their folders alike, and Linux does it anew each time. There the mark also says which disk it is, and it
/// ends when the disk goes away.
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct FolderMark(String);

/// The text is no mark of a folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the text is no mark of a folder")]
pub struct NotAMark;

/// What stands in the place of a folder now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FolderNow {
    /// The same folder.
    Same,
    /// Nothing that can be looked at. Its disk is possibly away for a moment, so ask nothing and touch
    /// nothing until something is there again.
    Away,
    /// Another one. Nothing of it may be opened before the user agreed.
    Another,
}

impl FolderMark {
    /// Opens a folder to compare it, and follows no link that stands in its place.
    ///
    /// What is then opened through this handle belongs to this folder, whatever takes its place later.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder is not there or cannot be read. [`FolderMark::now`] says what that
    /// means.
    pub fn open(folder: &Path) -> io::Result<File> {
        identity::open(folder)
    }

    /// Marks a folder, or returns nothing when the system does not tell about it.
    ///
    /// `is_doubted` takes the disk for one without marks of its own.
    pub(super) fn of(folder: &Path, is_doubted: bool) -> Option<Self> {
        let folder = identity::open(folder).ok()?;
        let number = identity::of(&folder)?;
        if is_doubted || identity::says_little(&folder, &number) {
            Self::with_disk(&number, &folder)
        } else {
            Some(Self(number))
        }
    }

    fn with_disk(number: &str, folder: &File) -> Option<Self> {
        let disk = identity::disk(folder)?;
        Some(Self(format!("{number}{DISK}{disk}")))
    }

    /// Returns the text for a file or another process.
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    /// Says whether an open folder is the one with this mark. When the system does not tell, it is not.
    ///
    /// It asks the system about the handle and opens no file, so it can be asked before each file.
    #[must_use]
    pub fn fits(&self, folder: &File) -> bool {
        let number = identity::of(folder);
        let now = if self.lasts() {
            number.map(Self)
        } else {
            number.and_then(|number| Self::with_disk(&number, folder))
        };
        now.as_ref() == Some(self)
    }

    /// Says what stands in the place of the folder now.
    ///
    /// The folder is one without links in its path, as [`ProjectRoot::folder`](crate::ProjectRoot::folder)
    /// is. A disk of a network can take long, so do not ask on the thread of the interface.
    #[must_use]
    pub fn now(&self, folder: &Path) -> FolderNow {
        // A link is new, because the path had none, and it can lead to another computer.
        let is_folder = folder
            .symlink_metadata()
            .map(|found| found.is_dir() || identity::is_a_disk(folder));
        match is_folder {
            Err(_) => return FolderNow::Away,
            Ok(false) => return FolderNow::Another,
            Ok(true) => {}
        }
        match identity::open(folder) {
            Err(_) => FolderNow::Away,
            Ok(open) if self.fits(&open) => FolderNow::Same,
            // Linux leaves an empty folder where a disk was connected.
            Ok(_) if is_empty(folder) => FolderNow::Away,
            Ok(_) => FolderNow::Another,
        }
    }

    /// Says whether another folder on the same disk took the place. Only a mark that does not last can tell.
    pub(super) fn is_on_the_same_disk(&self, folder: &Path) -> bool {
        let now = || identity::disk(&identity::open(folder).ok()?);
        let disk = self.0.split_once(DISK).map(|(_, disk)| disk);
        disk.is_some_and(|disk| now().is_some_and(|now| now == disk))
    }

    /// Says whether it still means something after the disk was away.
    pub(super) fn lasts(&self) -> bool {
        !self.0.contains(DISK)
    }
}

/// Returns the identity of a folder, for what the app keeps about it outside its folder. It also says
/// whether no other disk can have a folder with the same one, now and after the disk was away.
pub(super) fn identity(folder: &Path) -> Option<(String, bool)> {
    let folder = identity::open(folder).ok()?;
    let identity = identity::of(&folder)?;
    let is_sure = identity::is_sure(&folder, &identity);
    Some((identity, is_sure))
}

/// Returns the number of the disk that a folder lies on, as long as it is connected.
pub(super) fn number_of_disk(folder: &Path) -> Option<u64> {
    identity::number_of_disk(folder)
}

fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none())
}

impl TryFrom<String> for FolderMark {
    type Error = NotAMark;

    fn try_from(text: String) -> Result<Self, NotAMark> {
        let is_known = |sign: char| sign.is_ascii_alphanumeric() || sign == '-' || sign == DISK;
        let fits = !text.is_empty() && text.len() <= LONGEST && text.chars().all(is_known);
        fits.then_some(Self(text)).ok_or(NotAMark)
    }
}

impl From<FolderMark> for String {
    fn from(mark: FolderMark) -> Self {
        mark.0
    }
}

impl fmt::Debug for FolderMark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FolderMark(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::{FolderMark, FolderNow, LONGEST, NotAMark};

    #[test]
    fn a_text_from_another_process_is_checked() {
        for wrong in ["", "../x", "1 2", "1-2\n", &"1".repeat(LONGEST + 1)] {
            let mark = FolderMark::try_from(wrong.to_owned());
            assert_eq!(mark, Err(NotAMark), "{wrong:?}");
        }
    }

    #[test]
    fn a_mark_arrives_as_it_was_and_says_nothing_in_a_log() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a"), "").unwrap();
        let folder = folder.path().canonicalize().unwrap();
        for is_doubted in [false, true] {
            let mark = FolderMark::of(&folder, is_doubted).unwrap();
            let arrived = FolderMark::try_from(String::from(mark.clone())).unwrap();
            assert_eq!(arrived, mark);
            assert_eq!(arrived.now(&folder), FolderNow::Same);
            assert!(arrived.fits(&FolderMark::open(&folder).unwrap()));
            assert_eq!(mark.lasts(), !is_doubted);
            assert_eq!(format!("{mark:?}"), "FolderMark(..)");
        }
    }
}
