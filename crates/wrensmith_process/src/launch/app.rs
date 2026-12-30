// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#[cfg(target_os = "macos")]
use std::fs::{File, Metadata};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(unix)]
use super::patience::Patience;

/// How long the app may usually take to become a program. It takes about 10 ms.
///
/// A computer that stands still can take much longer. 10 seconds were not enough for a Mac under full load
/// with a guard against malware, and then a command fails that has nothing wrong.
pub(crate) const START_LIMIT: Duration = Duration::from_secs(30);

/// Is the program file of the app.
///
/// On macOS the app keeps it open. A person can move the app while it runs, and macOS then
/// tells where the open file is now.
#[derive(Debug)]
pub(crate) struct App {
    path: PathBuf,
    #[cfg(target_os = "macos")]
    file: Option<File>,
    #[cfg(unix)]
    patience: Patience,
}

impl App {
    pub(crate) fn at(path: &Path) -> Self {
        Self {
            path: path.into(),
            // NOTE: without it a move is not followed, and the start says why it failed.
            #[cfg(target_os = "macos")]
            file: File::open(path).ok(),
            #[cfg(unix)]
            patience: Patience::new(START_LIMIT),
        }
    }

    /// Sets how long a start waits for the app.
    #[cfg(unix)]
    pub(crate) fn with_limit(self, limit: Duration) -> Self {
        let patience = Patience::new(limit);
        Self { patience, ..self }
    }

    #[cfg(unix)]
    pub(crate) const fn patience(&self) -> &Patience {
        &self.patience
    }

    /// Returns where the app is now, or where it was when nobody knows.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn place(&self) -> PathBuf {
        self.path.clone()
    }

    /// Returns where the app is now, or where it was when nobody knows.
    ///
    /// <https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/fcntl.2.html>
    #[cfg(target_os = "macos")]
    pub(crate) fn place(&self) -> PathBuf {
        use std::os::unix::ffi::OsStringExt as _;
        self.file
            .as_ref()
            .and_then(|file| rustix::fs::getpath(file).ok())
            .map(|path| PathBuf::from(std::ffi::OsString::from_vec(path.into_bytes())))
            // A file that was deleted can still have its old path.
            .filter(|path| self.is_at(path))
            .unwrap_or_else(|| self.path.clone())
    }

    /// Says whether this is still the file that runs, and no other one with its name.
    #[cfg(target_os = "macos")]
    pub(crate) fn is_at(&self, path: &Path) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        let which = |file: Metadata| (file.dev(), file.ino());
        let ours = self.file.as_ref().and_then(|file| file.metadata().ok());
        ours.is_some() && ours.map(which) == path.metadata().ok().map(which)
    }
}

/// Says why the app could not start a program where its own file takes part in that: on macOS, and
/// on Linux for a terminal.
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
