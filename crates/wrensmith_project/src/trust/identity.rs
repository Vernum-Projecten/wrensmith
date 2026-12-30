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

/// Says whether no other disk can have a folder with the same identity, now and after the disk was
/// away. A copy of a whole disk is the exception.
///
/// Linux makes up the numbers on FAT and exFAT anew each time that it connects such a disk, and takes that
/// moment for the birth of the first folder on exFAT:
/// <https://github.com/torvalds/linux/blob/v6.12/fs/exfat/super.c>
/// <https://github.com/torvalds/linux/blob/v6.12/fs/fat/inode.c>
#[cfg(target_os = "linux")]
pub(super) fn is_sure(folder: &Path, identity: &str) -> bool {
    has_moment(identity) && !has_made_up_numbers(folder)
}

/// Says whether no other disk can have a folder with the same identity, now and after the disk was
/// away. A copy of a whole disk is the exception.
#[cfg(all(unix, not(target_os = "linux")))]
pub(super) fn is_sure(_folder: &Path, identity: &str) -> bool {
    has_moment(identity)
}

/// NOTE: statfs(2) of Linux, `MSDOS_SUPER_MAGIC` and `EXFAT_SUPER_MAGIC`.
#[cfg(target_os = "linux")]
fn has_made_up_numbers(folder: &Path) -> bool {
    const FAT: rustix::fs::FsWord = 0x4d44;
    const EXFAT: rustix::fs::FsWord = 0x2011_bab0;
    rustix::fs::statfs(folder).map_or(true, |disk| [FAT, EXFAT].contains(&disk.f_type))
}

/// Says whether the disk knows when the folder was made.
///
/// FAT counts its years from 1980, so the beginning of that year stands for a moment that it does not know:
/// <https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-dosdatetimetofiletime>
#[cfg(unix)]
fn has_moment(identity: &str) -> bool {
    /// The third day of 1980 in nanoseconds since 1970, because the disk has the time of its place.
    const KNOWN_FROM: u128 = 315_705_600_000_000_000;
    let made = identity.split_once('-');
    let made = made.and_then(|(_, made)| made.parse::<u128>().ok());
    made.is_some_and(|made| made >= KNOWN_FROM)
}

/// Returns the number of the disk that a folder lies on, as long as it is connected.
#[cfg(unix)]
pub(super) fn disk(folder: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt as _;
    Some(folder.metadata().ok()?.dev())
}

/// Returns the number of the disk that a folder lies on.
#[cfg(windows)]
pub(super) fn disk(folder: &Path) -> Option<u64> {
    let handle = winapi_util::Handle::from_path_any(folder).ok()?;
    let found = winapi_util::file::information(&handle).ok()?;
    Some(found.volume_serial_number())
}

/// Says whether no other disk can have a folder with the same identity. The number of the disk is in it,
/// and only a copy of a whole disk has the same one.
#[cfg(windows)]
pub(super) const fn is_sure(_folder: &Path, _identity: &str) -> bool {
    true
}

#[cfg(all(test, unix))]
mod tests {
    use super::has_moment;

    /// These are from real disks, connected with macOS.
    #[test]
    fn the_first_folder_of_a_fat_disk_says_too_little() {
        for (identity, expected) in [
            ("5-0", false),
            ("1-315529200000000000", false),
            ("892156218-1798644222881472891", true),
            ("2", false),
        ] {
            assert_eq!(has_moment(identity), expected, "{identity}");
        }
    }
}
