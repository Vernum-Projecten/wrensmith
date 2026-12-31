// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::File;
use std::io;
#[cfg(target_os = "linux")]
use std::os::fd::{AsRawFd as _, OwnedFd};

/// Keeps the number of a folder steady for as long as it lives.
///
/// Linux makes up the number of a folder on FAT and exFAT, and gives it another one after it forgot the folder.
/// It forgets none that is watched. An open folder does the same, and then nobody can take the disk away in
/// the usual way.
/// <https://man7.org/linux/man-pages/man7/inotify.7.html>
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub(crate) enum Held {
    Watch(OwnedFd),
    /// The system gives a person only some watches.
    Folder(#[expect(dead_code, reason = "it only has to stay open")] File),
}

/// The other systems have no made-up numbers.
#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub(crate) struct Held;

#[cfg(target_os = "linux")]
impl Held {
    /// Begins while the folder is open, so its number is the one that the open folder has.
    pub(crate) fn begin(folder: &File) -> io::Result<Self> {
        Self::watch(folder).or_else(|_| Self::open(folder))
    }

    fn watch(folder: &File) -> io::Result<Self> {
        use rustix::fs::inotify::{CreateFlags, WatchFlags, add_watch, init};
        let watch = init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        // This leads to the open folder itself, whatever stands in its place now.
        let path = format!("/proc/self/fd/{}", folder.as_raw_fd());
        add_watch(&watch, path, WatchFlags::DELETE_SELF | WatchFlags::ONLYDIR)?;
        Ok(Self::Watch(watch))
    }

    fn open(folder: &File) -> io::Result<Self> {
        folder.try_clone().map(Self::Folder)
    }

    /// Says whether the folder itself is open, so that its disk cannot be removed.
    pub(crate) const fn is_open(&self) -> bool {
        matches!(self, Self::Folder(_))
    }

    /// Says whether it still holds the folder. A watch ends when the folder is deleted or its disk goes, and
    /// then another folder can get the number.
    pub(crate) fn goes_on(&self) -> bool {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let Self::Watch(watch) = self else {
            return true;
        };
        // The end is the only thing that it tells, so nothing has to be read.
        let mut asked = [PollFd::new(watch, PollFlags::IN)];
        poll(&mut asked, Some(&Timespec::default())) == Ok(0)
    }
}

#[cfg(not(target_os = "linux"))]
#[expect(
    clippy::unnecessary_wraps,
    clippy::unused_self,
    reason = "Linux needs them"
)]
impl Held {
    pub(crate) const fn begin(_folder: &File) -> io::Result<Self> {
        Ok(Self)
    }

    pub(crate) const fn is_open(&self) -> bool {
        false
    }

    pub(crate) const fn goes_on(&self) -> bool {
        true
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs;

    use super::Held;
    use crate::mark::identity::open;

    #[test]
    fn a_watch_ends_with_its_folder_and_not_before() {
        let around = tempfile::tempdir().unwrap();
        let (folder, away) = (around.path().join("game"), around.path().join("away"));
        fs::create_dir_all(&folder).unwrap();
        let held = Held::watch(&open(&folder).unwrap()).unwrap();
        fs::write(folder.join("a"), "").unwrap();
        fs::remove_file(folder.join("a")).unwrap();
        fs::rename(&folder, &away).unwrap();
        assert!(held.goes_on());
        assert!(!held.is_open(), "the disk can go");
        fs::remove_dir(&away).unwrap();
        fs::create_dir_all(&folder).unwrap();
        assert!(!held.goes_on());
        assert!(!held.goes_on(), "it says so each time");
    }

    /// Without a watch the folder stays open, and the system keeps its number until that ends.
    #[test]
    fn an_open_folder_does_it_too() {
        use std::os::unix::fs::MetadataExt as _;
        let around = tempfile::tempdir().unwrap();
        let folder = around.path().join("game");
        fs::create_dir_all(&folder).unwrap();
        let held = Held::open(&open(&folder).unwrap()).unwrap();
        assert!(held.is_open());
        let number = folder.metadata().unwrap().ino();
        fs::remove_dir(&folder).unwrap();
        fs::create_dir_all(&folder).unwrap();
        assert!(held.goes_on());
        assert_ne!(folder.metadata().unwrap().ino(), number);
    }
}
