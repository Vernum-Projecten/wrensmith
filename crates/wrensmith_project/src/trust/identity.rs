// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;

/// Returns what tells a folder apart from another one that takes its place.
///
/// It is the number of the folder on its disk with the moment when it was made, because a
/// disk gives the number of a deleted folder to a new one. The number of the disk itself is not in
/// it on macOS and Linux, where it can change at each start of the computer.
#[cfg(unix)]
pub(super) fn of(folder: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    use std::time::UNIX_EPOCH;
    let found = folder.metadata().ok()?;
    let made = found
        .created()
        .ok()
        .and_then(|made| made.duration_since(UNIX_EPOCH).ok())
        // NOTE: our own design; an old disk that keeps no such moment leaves only the number.
        .map_or(0, |made| made.as_nanos());
    Some(format!("{}-{made}", found.ino()))
}

/// Returns what tells a folder apart from another one that takes its place.
///
/// The number of the folder counts on its own disk only, and a disk gives it to another one later:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information>
#[cfg(windows)]
pub(super) fn of(folder: &Path) -> Option<String> {
    let handle = winapi_util::Handle::from_path_any(folder).ok()?;
    let found = winapi_util::file::information(&handle).ok()?;
    Some(format!(
        "{}-{}-{}",
        found.volume_serial_number(),
        found.file_index(),
        found.creation_time().unwrap_or(0)
    ))
}
