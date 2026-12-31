// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells a folder apart from another one in its place.

pub(crate) mod held;
pub(crate) mod identity;

use std::fs::File;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::{cmp, fmt, fs, io};

use serde::{Deserialize, Serialize};

use held::Held;

/// Stands before the connection of the disk, in a mark that ends with it. No number has it.
const CONNECTION: char = '@';

/// No mark that the app makes is longer.
const LONGEST: usize = 200;

/// Tells the folder that the user trusted apart from another one that takes its place.
///
/// It can go to another process of the app, which compares it with [`FolderMark::fits`] before it opens or
/// writes a file. On the way it is a text that names no folder, with the same form on every system. A
/// malformed one is an error. Its [`Debug`](fmt::Debug) form does not show it, but everybody who can look at
/// the folder can work it out, so it is no secret.
///
/// It is the number of the folder, the moment when it was made and the UUID of its disk. On macOS and Linux
/// some disks say too little for that, such as those with FAT. There it has the connection of the disk
/// instead, and ends when the disk goes away.
///
/// Such a mark means something only while somebody holds the folder, because Linux makes up the number of a
/// folder on some disks. The mark from [`FolderMark::of`] and its copies do that, and one that came as a text
/// does not. So keep the first one until the other process has opened the folder with its own.
#[derive(Clone, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct FolderMark {
    text: String,
    held: Option<Arc<Held>>,
}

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
    /// Something is there, and the app may not look into it or cannot at this moment. So it is too as long as
    /// the system does not know yet which disk it is.
    Closed,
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

    /// Marks a folder, or returns nothing when nothing tells it apart from another one.
    ///
    /// `is_doubted` takes the disk for one that says too little.
    #[must_use]
    pub fn of(folder: &Path, is_doubted: bool) -> Option<Self> {
        let folder = identity::open(folder).ok()?;
        let lasting = (!is_doubted).then(|| Self::lasting(&folder)).flatten();
        lasting.or_else(|| Self::for_now(&folder)?.holding(&folder))
    }

    fn lasting(folder: &File) -> Option<Self> {
        let number = identity::of(folder)?;
        let disk = identity::lasting_disk(folder, &number)?;
        Some(Self {
            text: format!("{number}-{disk}"),
            held: None,
        })
    }

    /// Marks a folder with a number that counts while the folder is open or held.
    fn for_now(folder: &File) -> Option<Self> {
        let number = identity::of(folder)?;
        let disk = identity::connection(folder)?;
        Some(Self {
            text: format!("{number}{CONNECTION}{disk}"),
            held: None,
        })
    }

    fn holding(mut self, folder: &File) -> Option<Self> {
        self.held = Some(Arc::new(Held::begin(folder).ok()?));
        Some(self)
    }

    /// Says whether the folder is gone for good, or its disk was away. Another folder can have the same
    /// number then, so this mark fits none any more.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.held.as_ref().is_some_and(|held| !held.goes_on())
    }

    /// Says whether the folder stays open as long as this mark is there, so that nobody can remove its disk in the
    /// usual way. Linux does that when it can watch no more folders.
    #[must_use]
    pub fn keeps_the_disk(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.is_open())
    }

    /// Returns a mark of the same disk that fits no folder.
    #[must_use]
    pub fn of_no_folder(&self) -> Self {
        let disk = self
            .text
            .split_once(CONNECTION)
            .map_or("", |(_, disk)| disk);
        Self {
            text: format!("0-0{CONNECTION}{disk}"),
            held: None,
        }
    }

    /// Returns the text for a file or another process.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Says whether an open folder is the one with this mark. When the system does not tell, it is not.
    ///
    /// It asks the system about the handle and opens no file, so it can be asked before each file.
    #[must_use]
    pub fn fits(&self, folder: &File) -> bool {
        let now = if self.lasts() {
            Self::lasting(folder)
        } else {
            Self::for_now(folder)
        };
        now.as_ref() == Some(self) && !self.is_over()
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
            Err(error) if identity::is_closed(&error) => return FolderNow::Closed,
            Err(_) => return FolderNow::Away,
            Ok(false) => return FolderNow::Another,
            Ok(true) => {}
        }
        match identity::open(folder) {
            Err(error) if identity::is_closed(&error) => FolderNow::Closed,
            Err(_) => FolderNow::Away,
            Ok(open) if self.fits(&open) => FolderNow::Same,
            Ok(open)
                if self.has_no_name_yet(
                    identity::of(&open).as_deref(),
                    Self::lasting(&open).as_ref(),
                ) =>
            {
                FolderNow::Closed
            }
            // Linux leaves an empty folder where a disk was connected.
            Ok(_) if is_empty(folder) => FolderNow::Away,
            Ok(_) => FolderNow::Another,
        }
    }

    /// Says whether two folders are on the same disk, without a time in between in which it was away. Only
    /// marks that do not last can tell.
    #[must_use]
    pub fn has_the_connection_of(&self, other: &Self) -> bool {
        let connection = |mark: &Self| Some(mark.text.split_once(CONNECTION)?.1.to_owned());
        connection(self).is_some_and(|own| connection(other) == Some(own))
    }

    /// Says whether both folders have the same number and moment, whatever their disks say.
    #[must_use]
    pub fn has_the_number_of(&self, other: &Self) -> bool {
        self.number() == other.number()
    }

    fn number(&self) -> &str {
        let text = self.text.split(CONNECTION).next().unwrap_or(&self.text);
        let end = text.match_indices('-').nth(1);
        end.and_then(|(end, _)| text.get(..end)).unwrap_or(text)
    }

    /// Says whether an open folder has the same number and moment, and its disk does not say its name now.
    ///
    /// Linux can need a moment for that after a disk was connected.
    fn has_no_name_yet(&self, number: Option<&str>, lasting: Option<&Self>) -> bool {
        self.lasts() && lasting.is_none() && number == Some(self.number())
    }

    /// Says whether it still means something after the disk was away.
    #[must_use]
    pub fn lasts(&self) -> bool {
        !self.text.contains(CONNECTION)
    }
}

/// Returns the identity of a folder, for what the app keeps about it outside its folder. It also says
/// whether no other disk can have a folder with the same one, now and after the disk was away.
///
/// When the disk says too little, it is only the number of the folder.
#[must_use]
pub fn identity(folder: &Path) -> Option<(String, bool)> {
    let folder = identity::open(folder).ok()?;
    let lasting = FolderMark::lasting(&folder).map(|mark| (mark.into(), true));
    lasting.or_else(|| Some((identity::for_later(&folder)?, false)))
}

/// Returns the number of the disk that a folder lies on, as long as it is connected.
#[must_use]
pub fn number_of_disk(folder: &Path) -> Option<u64> {
    identity::number_of_disk(folder)
}

fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none())
}

impl TryFrom<String> for FolderMark {
    type Error = NotAMark;

    fn try_from(text: String) -> Result<Self, NotAMark> {
        let is_known =
            |sign: char| sign.is_ascii_alphanumeric() || sign == '-' || sign == CONNECTION;
        let fits = !text.is_empty() && text.len() <= LONGEST && text.chars().all(is_known);
        fits.then_some(Self { text, held: None }).ok_or(NotAMark)
    }
}

impl From<FolderMark> for String {
    fn from(mark: FolderMark) -> Self {
        mark.text
    }
}

/// Two are the same when they say the same, whoever holds the folder.
impl PartialEq for FolderMark {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Eq for FolderMark {}

impl PartialOrd for FolderMark {
    fn partial_cmp(&self, other: &Self) -> Option<cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FolderMark {
    fn cmp(&self, other: &Self) -> cmp::Ordering {
        self.text.cmp(&other.text)
    }
}

impl Hash for FolderMark {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.text.hash(state);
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

    /// The system can give the number of a deleted folder to the next one.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_mark_of_a_deleted_folder_fits_no_other_with_its_number() {
        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        let old = FolderMark::of(&game, true).unwrap();
        assert!(!old.is_over());
        std::fs::remove_dir(&game).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("a"), "").unwrap();
        let new = FolderMark::of(&game, true).unwrap();
        let same_number = FolderMark {
            text: new.text.clone(),
            held: old.held,
        };
        assert_eq!(new.now(&game), FolderNow::Same);
        assert_eq!(same_number, new);
        assert!(same_number.is_over());
        assert_eq!(same_number.now(&game), FolderNow::Another);
        let none = new.of_no_folder();
        assert!(none.has_the_connection_of(&new));
        assert_eq!(none.now(&game), FolderNow::Another);
    }

    /// Linux tells the name of some disks a moment after it connected them.
    #[test]
    fn a_disk_without_a_name_yet_is_not_another_one() {
        let mark = |text: &str| FolderMark::try_from(text.to_owned()).unwrap();
        let then = mark("7-9-4E92-D923");
        for (number, lasting, expected) in [
            (Some("7-9"), None, true),
            (Some("7-9"), Some("7-9-0000-0000"), false),
            (Some("8-9"), None, false),
            (None, None, false),
        ] {
            let lasting = lasting.map(mark);
            let is_waiting = then.has_no_name_yet(number, lasting.as_ref());
            assert_eq!(is_waiting, expected, "{number:?}");
        }
        assert!(!mark("7-9@3").has_no_name_yet(Some("7-9"), None));
        assert!(then.has_the_number_of(&mark("7-9@3")));
        assert!(!then.has_the_number_of(&mark("7-8@3")));
        assert!(!then.has_the_number_of(&mark("7-90@3")));
    }
}
