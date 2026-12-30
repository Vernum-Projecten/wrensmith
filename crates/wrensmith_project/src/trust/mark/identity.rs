// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::File;
use std::io;
use std::path::Path;

/// Opens a folder to look at it, and follows no link that stands in its place.
#[cfg(unix)]
pub(super) fn open(folder: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags};
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    Ok(rustix::fs::open(folder, flags, Mode::empty())?.into())
}

/// Opens a folder to look at it, and follows no link that stands in its place.
///
/// Windows opens a folder only with the first of these, and a link itself only with the second:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew>
#[cfg(windows)]
pub(super) fn open(folder: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if !is_a_disk(folder) {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    File::options().read(true).custom_flags(flags).open(folder)
}

/// Says whether Windows shows a whole disk at this folder. For the system that looks like a link, but it
/// belongs to the path.
/// <https://learn.microsoft.com/en-us/windows/win32/fileio/volume-mount-points>
#[cfg(windows)]
pub(super) fn is_a_disk(folder: &Path) -> bool {
    let target = folder.read_link().ok();
    let target = target.as_deref().and_then(Path::to_str);
    target.is_some_and(|target| {
        let name = target.trim_start_matches(['\\', '?', '.']);
        name.starts_with("Volume{")
    })
}

/// A whole disk at a folder looks like any other folder.
#[cfg(unix)]
pub(super) const fn is_a_disk(_folder: &Path) -> bool {
    false
}

/// Returns what tells a folder apart from another one that takes its place.
///
/// It is the number of the folder on its disk with the moment when it was made, because a
/// disk gives the number of a deleted folder to a new one. The number of the disk itself is not in
/// it on macOS and Linux, where it can change at each start of the computer.
#[cfg(unix)]
pub(super) fn of(folder: &File) -> Option<String> {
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
pub(super) fn of(folder: &File) -> Option<String> {
    let found = winapi_util::file::information(folder).ok()?;
    Some(format!(
        "{}-{}-{}",
        found.volume_serial_number(),
        found.file_index(),
        found.creation_time().unwrap_or(0)
    ))
}

/// Says whether another disk can have a folder with the same identity by chance.
///
/// That is so on FAT and exFAT, which number their folders alike, and on a disk that does not know when the
/// folder was made. Linux makes the numbers up each time that it connects a disk with FAT:
/// <https://github.com/torvalds/linux/blob/v6.12/fs/fat/inode.c>
/// <https://github.com/torvalds/linux/blob/v6.12/fs/exfat/super.c>
#[cfg(unix)]
pub(super) fn says_little(folder: &File, identity: &str) -> bool {
    !has_moment(identity) || is_fat(folder)
}

/// The number of the disk is in the identity on Windows.
#[cfg(windows)]
pub(super) const fn says_little(_folder: &File, _identity: &str) -> bool {
    false
}

/// Says whether a folder has the same identity when its disk comes back, and no other one gets it by chance.
/// A copy of a whole disk is the exception.
///
/// macOS takes the numbers on FAT from the disk itself, so there the moment tells two of them apart.
#[cfg(unix)]
pub(super) fn is_sure(folder: &File, identity: &str) -> bool {
    has_moment(identity) && (cfg!(target_os = "macos") || !is_fat(folder))
}

/// The number of the disk is in the identity on Windows.
#[cfg(windows)]
pub(super) const fn is_sure(_folder: &File, _identity: &str) -> bool {
    true
}

/// Returns the number of the disk that a folder lies on, as long as it is connected.
#[cfg(unix)]
pub(super) fn number_of_disk(folder: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt as _;
    Some(folder.metadata().ok()?.dev())
}

/// Returns the number of the disk that a folder lies on.
#[cfg(windows)]
pub(super) fn number_of_disk(folder: &Path) -> Option<u64> {
    let found = winapi_util::file::information(open(folder).ok()?).ok()?;
    Some(found.volume_serial_number())
}

/// NOTE: statfs(2) of Linux, `MSDOS_SUPER_MAGIC` and `EXFAT_SUPER_MAGIC`.
#[cfg(target_os = "linux")]
fn is_fat(folder: &File) -> bool {
    const FAT: rustix::fs::FsWord = 0x4d44;
    const EXFAT: rustix::fs::FsWord = 0x2011_bab0;
    rustix::fs::fstatfs(folder).map_or(true, |disk| [FAT, EXFAT].contains(&disk.f_type))
}

#[cfg(target_os = "macos")]
fn is_fat(folder: &File) -> bool {
    rustix::fs::fstatfs(folder).map_or(true, |disk| {
        let name = disk.f_fstypename.map(i8::cast_unsigned);
        let name = name.split(|sign| *sign == 0).next();
        [Some(&b"msdos"[..]), Some(&b"exfat"[..])].contains(&name)
    })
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

/// Tells a disk that is connected now apart from another one, and from itself after it was away.
///
/// Linux 6.8 has a number for each time that a disk is connected, and never uses one twice. An older Linux
/// gives such a number to another disk later: <https://man7.org/linux/man-pages/man2/statx.2.html>
#[cfg(target_os = "linux")]
pub(super) fn disk(folder: &File) -> Option<String> {
    use rustix::fs::{AtFlags, StatxFlags, statx};
    // NOTE: statx(2), `STATX_MNT_ID_UNIQUE`, which `rustix` has no name for.
    const UNIQUE: StatxFlags = StatxFlags::from_bits_retain(0x4000);
    let found = statx(
        folder,
        c"",
        AtFlags::EMPTY_PATH,
        UNIQUE | StatxFlags::MNT_ID,
    )
    .ok()?;
    Some(found.stx_mnt_id.to_string())
}

/// Tells a disk that is connected now apart from another one. A copy of a whole disk looks the same.
/// <https://developer.apple.com/documentation/foundation/nsurlvolumeuuidstringkey>
#[cfg(target_os = "macos")]
pub(super) fn disk(folder: &File) -> Option<String> {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{NSArray, NSString, NSURL};
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::MetadataExt as _;
    let number = folder.metadata().ok()?.dev();
    // The disk cannot go away while the folder is open, so this path leads to the same disk.
    let path = rustix::fs::getpath(folder).ok()?;
    let path = Path::new(OsStr::from_bytes(path.as_bytes()));
    let name = autoreleasepool(|_| {
        // Only unsafe code can read the constant of Apple, so its name stands here.
        let key = NSString::from_str("NSURLVolumeUUIDStringKey");
        let folder = NSURL::from_directory_path(path)?;
        let found = folder.resourceValuesForKeys_error(&NSArray::from_slice(&[&*key]));
        let answer = found.ok()?.objectForKey(&key)?;
        Some(answer.downcast_ref::<NSString>()?.to_string())
    });
    Some(format!("{number}-{}", name.unwrap_or_default()))
}

/// Tells a disk apart from another one, by the number that it got when it was made.
#[cfg(windows)]
pub(super) fn disk(folder: &File) -> Option<String> {
    let found = winapi_util::file::information(folder).ok()?;
    Some(found.volume_serial_number().to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::{disk, has_moment, of, open, says_little};

    /// The disk with the folder for tests is a usual one. On macOS this also shows that the name of the
    /// question to Apple is right.
    #[test]
    fn a_usual_disk_has_a_name_and_says_enough() {
        let around = tempfile::tempdir().unwrap();
        let folder = open(around.path()).unwrap();
        let identity = of(&folder).unwrap();
        assert!(!says_little(&folder, &identity), "{identity}");
        let name = disk(&folder).unwrap();
        assert!(
            name.split('-').count() > if cfg!(target_os = "macos") { 5 } else { 0 },
            "{name}"
        );
    }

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
