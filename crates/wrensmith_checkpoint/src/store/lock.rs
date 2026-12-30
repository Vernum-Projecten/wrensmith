// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::thread;
use std::time::Duration;

use crate::work::Step;
use crate::{StoreError, Work};

const PAUSE: Duration = Duration::from_millis(20);

/// Keeps every other session out of a store until it is dropped, also one in another app.
///
/// The system lets go of it when a program ends in any way.
#[derive(Debug)]
pub(crate) struct Held(#[expect(dead_code, reason = "closing the file ends the lock")] File);

/// Waits for the lock, for as long as `work` goes on.
pub(crate) fn hold(folder: &Path, work: &Work<'_>) -> Result<Held, StoreError> {
    let path = folder.join("lock");
    let error = |source| StoreError::at(&path, source);
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.write(true).create(true).truncate(false).open(&path);
    let file = file.map_err(error)?;
    loop {
        work.check()?;
        match file.try_lock() {
            Ok(()) => return Ok(Held(file)),
            Err(TryLockError::WouldBlock) => work.tell(Step::Waiting, 0, None),
            // Without a lock another session could remove what this one needs.
            Err(TryLockError::Error(source)) => return Err(error(source)),
        }
        thread::sleep(PAUSE);
    }
}
