// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Files that are opened from an open folder, after it was compared.
//!
//! A path is looked up anew each time, and another folder can take its place between two looks. An open
//! folder stays the one that it is, also when it moves.

use std::cmp::Ordering;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use cap_std::fs::OpenOptions;

use crate::again::look_again;
use crate::folder::OpenFolder;
use crate::mark::held::Held;
use crate::mark::identity::hold;
use crate::mark::{FolderMark, FolderNow};

/// Why nothing of a project can be opened: the folder that the person trusted is not in its place.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum WrongFolder {
    /// Nothing is there. Its disk is possibly away for a moment. A folder that the system does not open now
    /// is something else, and gives the error of the system.
    #[error("the folder of the project is away")]
    Away,
    /// Another folder is there, or the system cannot tell.
    #[error("this is not the folder that was trusted")]
    Another,
}

impl WrongFolder {
    /// Finds it in an error from the system.
    #[must_use]
    pub fn of(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref().copied()
    }
}

/// The folder that a person trusted.
#[derive(Debug)]
pub(crate) struct Trusted {
    folder: PathBuf,
    mark: FolderMark,
    /// Holds a folder whose mark does not last, since it was first opened here. The process that made the
    /// mark can let go then.
    held: Mutex<Option<Held>>,
    seen: Mutex<Seen>,
}

/// What stood in the place of the folder.
#[derive(Debug, Default)]
struct Seen {
    last: Option<WrongFolder>,
    /// What nobody asked for yet.
    untold: Vec<WrongFolder>,
}

impl Trusted {
    pub(crate) fn new(folder: PathBuf, mark: FolderMark) -> Self {
        Self {
            folder,
            mark,
            held: Mutex::default(),
            seen: Mutex::default(),
        }
    }

    /// Opens the folder when it is still the trusted one. Let go of it soon, because nobody can move the
    /// folder on Windows meanwhile.
    pub(crate) fn enter(&self) -> io::Result<OpenFolder> {
        let entered = self.compare();
        let wrong = entered.as_ref().err().and_then(WrongFolder::of);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(wrong) = wrong
            && seen.last != Some(wrong)
            && !seen.untold.contains(&wrong)
        {
            seen.untold.push(wrong);
        }
        seen.last = wrong;
        entered
    }

    /// Returns what stood in the place of the folder since the last call, also when it is back.
    pub(crate) fn take_seen(&self) -> Vec<WrongFolder> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut seen.untold)
    }

    fn compare(&self) -> io::Result<OpenFolder> {
        let passes = |refused: &Refused| matches!(refused, Refused::ForNow(_));
        let entered = look_again(|| self.compare_once(), passes);
        entered.map_err(|refused| match refused {
            Refused::ForNow(error) | Refused::Now(error) => error,
        })
    }

    /// Says whether the folder with this number is still the one that was there first.
    fn is_held(&self, folder: &File) -> io::Result<bool> {
        if self.mark.lasts() {
            return Ok(true);
        }
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(held) = &*held {
            return Ok(held.goes_on());
        }
        *held = Some(Held::begin(folder)?);
        Ok(true)
    }

    fn compare_once(&self) -> Result<OpenFolder, Refused> {
        let opened = match hold(&self.folder) {
            Ok(folder) if self.mark.fits(&folder) => match self.is_held(&folder) {
                Ok(true) => return Ok(OpenFolder::new(folder, &self.folder)),
                Ok(false) => Ok(folder),
                Err(error) => return Err(Refused::ForNow(error)),
            },
            Err(error) if is_being_moved(&error) => return Err(Refused::ForNow(error)),
            opened => opened,
        }
        .map(drop);
        let wrong = |wrong| Err(Refused::Now(io::Error::other(wrong)));
        match (self.mark.now(&self.folder), opened) {
            (FolderNow::Away, _) => wrong(WrongFolder::Away),
            (FolderNow::Another, _) | (FolderNow::Same, Ok(())) => wrong(WrongFolder::Another),
            // It can be the right one. Linux does not know the name of a disk right after it came.
            (FolderNow::Closed, Ok(())) => Err(Refused::ForNow(io::ErrorKind::ResourceBusy.into())),
            // It came back meanwhile, or the system does not let us in now and says why.
            (FolderNow::Same | FolderNow::Closed, Err(error)) => Err(Refused::ForNow(error)),
        }
    }
}

/// Why the folder is not open.
enum Refused {
    /// Another look in a moment can say something else.
    ForNow(io::Error),
    Now(io::Error),
}

/// Two are the same when they mean the same folder, whatever was seen there.
impl PartialEq for Trusted {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Trusted {}

impl PartialOrd for Trusted {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Trusted {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

impl Hash for Trusted {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl Trusted {
    const fn key(&self) -> (&PathBuf, &FolderMark) {
        (&self.folder, &self.mark)
    }
}

/// Whether another program has the folder open in that moment to move it, on Windows.
fn is_being_moved(error: &io::Error) -> bool {
    // NOTE: Microsoft, System Error Codes; 32 is a sharing violation.
    cfg!(windows) && error.raw_os_error() == Some(32)
}

/// What the system says about a place in a project without opening it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct About {
    /// What stands there.
    pub kind: Kind,
    /// The length of a file in bytes.
    pub length: u64,
    /// When it last changed, if the system knows.
    pub changed: Option<SystemTime>,
}

/// What stands at a place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// An ordinary file.
    File,
    /// A folder.
    Folder,
    /// Something else, such as a pipe or a device.
    Other,
}

impl About {
    fn new(is_file: bool, is_folder: bool, length: u64, changed: Option<SystemTime>) -> Self {
        let kind = match (is_file, is_folder) {
            (true, _) => Kind::File,
            (_, true) => Kind::Folder,
            _ => Kind::Other,
        };
        Self {
            kind,
            length,
            changed,
        }
    }
}

impl From<&fs::Metadata> for About {
    fn from(found: &fs::Metadata) -> Self {
        let changed = found.modified().ok();
        Self::new(found.is_file(), found.is_dir(), found.len(), changed)
    }
}

impl From<&cap_std::fs::Metadata> for About {
    fn from(found: &cap_std::fs::Metadata) -> Self {
        let changed = found
            .modified()
            .ok()
            .map(cap_std::time::SystemTime::into_std);
        Self::new(found.is_file(), found.is_dir(), found.len(), changed)
    }
}

/// Opens a file to read it. Refuses what only has the name of one, and does not wait for a pipe.
///
/// `look` asks about it first, because only opening a device can already do something.
pub(crate) fn open_file(
    look: impl FnOnce() -> io::Result<About>,
    open: impl FnOnce() -> io::Result<File>,
) -> io::Result<File> {
    has_kind_of_file(look()?.kind)?;
    let file = open()?;
    // Something else can have taken the name since the first look.
    has_kind_of_file(About::from(&file.metadata()?).kind)?;
    Ok(file)
}

fn has_kind_of_file(kind: Kind) -> io::Result<()> {
    match kind {
        Kind::File => Ok(()),
        Kind::Folder => Err(io::ErrorKind::IsADirectory.into()),
        Kind::Other => Err(io::ErrorKind::InvalidInput.into()),
    }
}

#[cfg(unix)]
pub(crate) fn reading() -> OpenOptions {
    use cap_std::fs::OpenOptionsExt as _;
    let mut options = OpenOptions::new();
    let flags = rustix::fs::OFlags::NONBLOCK;
    options.read(true).custom_flags(flags.bits().cast_signed());
    options
}

#[cfg(windows)]
pub(crate) fn reading() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true);
    options
}

pub(crate) fn open_path(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed());
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    const FILE: About = About {
        kind: Kind::File,
        length: 0,
        changed: None,
    };

    /// Only opening a device can already do something, so nothing but a file is opened.
    #[test]
    fn what_does_not_look_like_a_file_is_never_opened() {
        for (kind, expected) in [
            (Kind::Folder, io::ErrorKind::IsADirectory),
            (Kind::Other, io::ErrorKind::InvalidInput),
        ] {
            let look = || Ok(About { kind, ..FILE });
            let mut is_opened = false;
            let opened = open_file(look, || {
                is_opened = true;
                tempfile::tempfile()
            });
            assert_eq!(opened.map_err(|error| error.kind()).err(), Some(expected));
            assert!(!is_opened, "{kind:?}");
        }
        assert!(open_file(|| Ok(FILE), tempfile::tempfile).is_ok());
    }

    #[test]
    fn a_folder_that_took_the_name_of_a_file_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let opened = open_file(|| Ok(FILE), || hold(folder.path()));
        let refused = opened.map_err(|error| error.kind()).err();
        assert_eq!(refused, Some(io::ErrorKind::IsADirectory));
    }

    /// A virus scanner can hold a new file on Windows for a moment, and its folder cannot move then.
    fn move_folder(from: &Path, to: &Path) {
        let begun = Instant::now();
        while let Err(error) = fs::rename(from, to) {
            assert!(begun.elapsed() < Duration::from_secs(30), "{error}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn the_same_news_waits_only_once() {
        let around = tempfile::tempdir().unwrap();
        let place = around.path().canonicalize().unwrap().join("game");
        let (ours, other) = (place.with_file_name("ours"), place.with_file_name("other"));
        for folder in [&place, &other] {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join("a"), "").unwrap();
        }
        let trusted = Trusted::new(place.clone(), FolderMark::of(&place, false).unwrap());
        move_folder(&place, &ours);
        for _ in 0..3 {
            assert!(trusted.enter().is_err());
            move_folder(&other, &place);
            assert!(trusted.enter().is_err());
            move_folder(&place, &other);
        }
        assert_eq!(
            trusted.take_seen(),
            [WrongFolder::Away, WrongFolder::Another]
        );
        assert_eq!(trusted.take_seen(), []);
    }

    /// The folder is the right one, and the system does not let us in for a moment.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_closed_for_a_moment_is_opened() {
        use std::os::unix::fs::PermissionsExt as _;
        let around = tempfile::tempdir().unwrap();
        let place = around.path().canonicalize().unwrap().join("game");
        fs::create_dir_all(&place).unwrap();
        fs::write(place.join("a"), "").unwrap();
        let trusted = Trusted::new(place.clone(), FolderMark::of(&place, false).unwrap());
        let allow = |mode| fs::set_permissions(&place, fs::Permissions::from_mode(mode)).unwrap();
        allow(0o000);
        assert!(matches!(trusted.compare_once(), Err(Refused::ForNow(_))));
        thread::scope(|scope| {
            let enters = scope.spawn(|| trusted.enter().map(drop));
            thread::sleep(Duration::from_millis(100));
            allow(0o755);
            assert!(enters.join().unwrap().is_ok());
        });
        assert_eq!(trusted.take_seen(), []);
    }

    /// The mark of another process holds nothing here, so this one notices itself that the folder went.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_folder_with_the_number_of_the_old_one_is_another() {
        let around = tempfile::tempdir().unwrap();
        let place = around.path().canonicalize().unwrap().join("game");
        let make = || {
            fs::create_dir_all(&place).unwrap();
            fs::write(place.join("a"), "").unwrap();
            let mark = FolderMark::of(&place, true).unwrap();
            FolderMark::try_from(String::from(mark)).unwrap()
        };
        let mut trusted = Trusted::new(place.clone(), make());
        assert!(trusted.enter().is_ok());
        assert!(trusted.enter().is_ok());
        fs::remove_dir_all(&place).unwrap();
        // As if the system gave its number to the next one.
        trusted.mark = make();
        let wrong = trusted
            .enter()
            .err()
            .and_then(|error| WrongFolder::of(&error));
        assert_eq!(wrong, Some(WrongFolder::Another));
    }
}
