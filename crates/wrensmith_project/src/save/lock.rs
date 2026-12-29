// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;
use std::sync::{self, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use super::create_private_folder;
use crate::folders::Folders;

/// How long one change waits for another one. A change takes far less than this.
const LIMIT: Duration = Duration::from_secs(5);

const PAUSE: Duration = Duration::from_millis(5);

/// Lets one change of a file finish before the next begins, in all processes together.
///
/// The lock is a file of its own in the data folder, because the file that changes is
/// replaced each time. The system lets go of it when a process ends.
#[derive(Debug)]
pub(crate) struct ChangeLock {
    path: PathBuf,
    limit: Duration,
    /// Still works where the file system has no locks.
    here: Mutex<()>,
}

/// Another change did not finish in time.
#[derive(Debug)]
pub(crate) struct StillHeld;

/// Keeps others out until it is dropped.
#[derive(Debug)]
pub(crate) struct Held<'a> {
    _file: Option<File>,
    _here: MutexGuard<'a, ()>,
}

impl ChangeLock {
    pub(crate) fn new(folders: &Folders, name: &str) -> Self {
        Self {
            path: folders.data().join("locks").join(format!("{name}.lock")),
            limit: LIMIT,
            here: Mutex::new(()),
        }
    }

    #[cfg(test)]
    pub(super) fn with_limit(self, limit: Duration) -> Self {
        Self { limit, ..self }
    }

    pub(crate) fn hold(&self) -> Result<Held<'_>, StillHeld> {
        let end = Instant::now().checked_add(self.limit);
        let is_late = || end.is_none_or(|end| Instant::now() >= end);
        let here = loop {
            match self.here.try_lock() {
                Ok(here) => break here,
                Err(sync::TryLockError::Poisoned(here)) => break here.into_inner(),
                Err(sync::TryLockError::WouldBlock) if is_late() => return Err(StillHeld),
                Err(sync::TryLockError::WouldBlock) => thread::sleep(PAUSE),
            }
        };
        // NOTE: our own design; some network drives have no locks. A setting is still saved
        // there, and the last look before a file is replaced finds nearly every other change.
        let Ok(file) = self.open() else {
            return Ok(Held {
                _file: None,
                _here: here,
            });
        };
        loop {
            match file.try_lock() {
                Ok(()) => {
                    return Ok(Held {
                        _file: Some(file),
                        _here: here,
                    });
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(_)) => {
                    return Ok(Held {
                        _file: None,
                        _here: here,
                    });
                }
            }
            if is_late() {
                return Err(StillHeld);
            }
            thread::sleep(PAUSE);
        }
    }

    fn open(&self) -> io::Result<File> {
        if let Some(folder) = self.path.parent() {
            create_private_folder(folder)?;
        }
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(false);
        options.open(&self.path)
    }
}
