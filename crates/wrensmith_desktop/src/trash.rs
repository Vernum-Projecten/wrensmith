// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The trash of the system, so that a person gets a file back in the way that they know.

use std::io;
use std::path::Path;

/// The system deleted a file for good, although it said before that the file goes to the trash.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("the system deleted the file for good")]
pub struct DeletedForGood;

/// Moves a file to the trash of the system. It never deletes one for good by itself.
///
/// It waits for the disk and the desktop, so call it on a thread of its own.
///
/// # Errors
///
/// Returns an error when the system has no trash for this file, or does not move it. The file stays then. With
/// [`DeletedForGood`] inside the error it is gone.
pub fn move_to_trash(file: &Path) -> io::Result<()> {
    system(file)
}

/// NOTE: Apple, `FileManager.trashItem(at:resultingItemURL:)`.
#[cfg(target_os = "macos")]
fn system(file: &Path) -> io::Result<()> {
    use objc2_foundation::{NSFileManager, NSURL};

    let url = NSURL::from_file_path(file).ok_or(io::ErrorKind::InvalidInput)?;
    let moved = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None);
    moved.map_err(|error| io::Error::other(error.localizedDescription().to_string()))
}

/// NOTE: XDG Desktop Portal, `org.freedesktop.portal.Trash`. It takes a file that the app can read and write.
#[cfg(target_os = "linux")]
fn system(file: &Path) -> io::Result<()> {
    use ashpd::desktop::trash::trash_file;
    use futures_lite::future::block_on;

    let file = std::fs::File::options().read(true).write(true).open(file)?;
    block_on(trash_file(&file)).map_err(io::Error::other)
}

#[cfg(windows)]
fn system(file: &Path) -> io::Result<()> {
    use wrensmith_windows::{Went, move_to_trash};

    match move_to_trash(&wrensmith_project::readable(file))? {
        Went::ToTheTrash => Ok(()),
        Went::ForGood => Err(io::Error::other(DeletedForGood)),
    }
}
