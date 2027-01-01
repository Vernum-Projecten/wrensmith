// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#[cfg(unix)]
use std::fs::{File, Metadata};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long the app may usually take to become a program. It takes about 10 ms.
///
/// A computer that stands still can take much longer. 10 seconds were not enough for a Mac under full load
/// with a guard against malware, and then a command fails that has nothing wrong.
pub(crate) const START_LIMIT: Duration = Duration::from_secs(30);

/// Is the program file of the app.
///
/// On macOS and Linux the app keeps it open, because every start there goes through it. A person can
/// move the app while it runs, and the system then tells where the open file is now.
#[derive(Debug)]
pub(crate) struct App {
    path: PathBuf,
    #[cfg(unix)]
    file: Option<File>,
    /// How long a start waits for the app to become the program.
    #[cfg(unix)]
    limit: Duration,
}

impl App {
    pub(crate) fn at(path: &Path) -> Self {
        Self {
            path: path.into(),
            // NOTE: without it a move is not followed, and the start says why it failed.
            #[cfg(unix)]
            file: File::open(path).ok(),
            #[cfg(unix)]
            limit: START_LIMIT,
        }
    }

    /// Sets how long a start waits for the app.
    #[cfg(unix)]
    pub(crate) fn with_limit(self, limit: Duration) -> Self {
        Self { limit, ..self }
    }

    #[cfg(unix)]
    pub(crate) const fn limit(&self) -> Duration {
        self.limit
    }

    /// Returns where the app is now, or where it was when nobody knows.
    #[cfg(windows)]
    pub(crate) fn place(&self) -> PathBuf {
        self.path.clone()
    }

    /// Returns where the app is now, or where it was when nobody knows.
    ///
    /// A file that is gone on Linux can still be started through the app that has it open.
    #[cfg(unix)]
    pub(crate) fn place(&self) -> PathBuf {
        self.file
            .as_ref()
            .and_then(place_of)
            // A file that was deleted can still have its old path.
            .filter(|path| self.is_at(path))
            .or_else(|| self.still_open())
            .unwrap_or_else(|| self.path.clone())
    }

    /// Returns a path to the open file when nothing stands in its old place.
    ///
    /// <https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html>
    #[cfg(all(unix, not(target_os = "macos")))]
    fn still_open(&self) -> Option<PathBuf> {
        use std::os::fd::AsRawFd as _;
        let file = self.file.as_ref().filter(|_| !self.path.exists())?;
        Some(format!("/proc/{}/fd/{}", std::process::id(), file.as_raw_fd()).into())
    }

    /// Returns nothing, because macOS cannot start a file that is gone.
    #[cfg(target_os = "macos")]
    #[expect(clippy::unused_self, reason = "Linux needs it")]
    fn still_open(&self) -> Option<PathBuf> {
        None
    }

    /// Says whether this is still the file that runs, and no other one with its name.
    #[cfg(unix)]
    pub(crate) fn is_at(&self, path: &Path) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        let which = |file: Metadata| (file.dev(), file.ino());
        let ours = self.file.as_ref().and_then(|file| file.metadata().ok());
        ours.is_some() && ours.map(which) == path.metadata().ok().map(which)
    }
}

/// Asks the system where an open file is.
///
/// <https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/fcntl.2.html>
#[cfg(target_os = "macos")]
fn place_of(file: &File) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt as _;
    let path = rustix::fs::getpath(file).ok()?;
    Some(std::ffi::OsString::from_vec(path.into_bytes()).into())
}

/// Asks the system where an open file is.
///
/// <https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html>
#[cfg(all(unix, not(target_os = "macos")))]
fn place_of(file: &File) -> Option<PathBuf> {
    use std::os::fd::AsRawFd as _;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
}

/// Says why the app could not start a program, because its own file takes part in that on macOS and
/// Linux.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum AppProblem {
    /// Its file is gone, or another version stands there.
    #[error("the app was moved or replaced while it runs")]
    Moved,
    /// The new process ended before it became the program.
    #[error("the new process ended before it became the program ({0})")]
    Ended(crate::ending::Ended),
    /// The new process did not answer in time.
    #[error("the new process did not answer in time")]
    Silent,
}
