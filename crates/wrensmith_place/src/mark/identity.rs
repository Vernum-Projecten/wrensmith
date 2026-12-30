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
    opening(folder).open(folder)
}

#[cfg(windows)]
fn opening(folder: &Path) -> std::fs::OpenOptions {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if !is_a_disk(folder) {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    let mut options = File::options();
    options.read(true).custom_flags(flags);
    options
}

/// Opens a folder as [`open`] does, for work in it.
#[cfg(unix)]
pub(crate) fn hold(folder: &Path) -> io::Result<File> {
    open(folder)
}

/// Opens a folder as [`open`] does, for work in it. Nobody can move or delete the folder meanwhile.
///
/// `cap-std` asks for that on Windows, because it lists and renames by the path of the folder:
/// <https://docs.rs/cap-std/4.0.3/cap_std/fs/struct.Dir.html#method.from_std_file>
#[cfg(windows)]
pub(crate) fn hold(folder: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    let mut options = opening(folder);
    options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    options.open(folder)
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
///
/// The first folder has the same number on every disk of a kind, and many tools give it a moment in whole
/// seconds. So two disks that were made together would look the same. There the name of the disk is in it
/// too, when the system tells one that lasts.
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
    let identity = format!("{}-{made}", found.ino());
    let is_coarse = !has_exact_moment(&identity) || is_fat(folder);
    let name = if is_coarse {
        lasting_name(folder)
    } else {
        None
    };
    Some(name.map_or_else(|| identity.clone(), |name| format!("{identity}-{name}")))
}

/// Returns a name of the disk that stays the same after a new start of the computer.
///
/// Linux folds the UUID of the disk into `f_fsid` for these two kinds. Others put the number of the device
/// there, which another disk can get. `FS_IOC_GETFSUUID` tells more, from Linux 6.9 and with unsafe code.
/// <https://github.com/torvalds/linux/blob/v6.12/fs/ext4/super.c>
/// <https://github.com/torvalds/linux/blob/v6.12/fs/btrfs/super.c>
#[cfg(target_os = "linux")]
fn lasting_name(folder: &File) -> Option<String> {
    // NOTE: statfs(2) of Linux, `EXT4_SUPER_MAGIC` and `BTRFS_SUPER_MAGIC`.
    const EXT: rustix::fs::FsWord = 0xef53;
    const BTRFS: rustix::fs::FsWord = 0x9123_683e;
    let kind = rustix::fs::fstatfs(folder).ok()?.f_type;
    let name = rustix::fs::fstatvfs(folder).ok()?.f_fsid;
    ([EXT, BTRFS].contains(&kind) && name != 0).then(|| format!("{name:x}"))
}

#[cfg(target_os = "macos")]
fn lasting_name(folder: &File) -> Option<String> {
    uuid(folder)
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
/// folder was made. It is also so when that moment is a whole second and the disk has no name that lasts.
/// Linux makes the numbers up each time that it connects a disk with FAT:
/// <https://github.com/torvalds/linux/blob/v6.12/fs/fat/inode.c>
/// <https://github.com/torvalds/linux/blob/v6.12/fs/exfat/super.c>
#[cfg(unix)]
pub(super) fn says_little(folder: &File, identity: &str) -> bool {
    let has_name = identity.split('-').nth(2).is_some();
    !has_moment(identity) || is_fat(folder) || !(has_name || has_exact_moment(identity))
}

/// The number of the disk is in the identity on Windows.
#[cfg(windows)]
pub(super) const fn says_little(_folder: &File, _identity: &str) -> bool {
    false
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
    moment(identity).is_some_and(|made| made >= KNOWN_FROM)
}

/// Says whether the moment has a part of a second. Then no other disk has the same one by chance.
#[cfg(unix)]
fn has_exact_moment(identity: &str) -> bool {
    moment(identity).is_some_and(|made| made % 1_000_000_000 != 0)
}

#[cfg(unix)]
fn moment(identity: &str) -> Option<u128> {
    identity.split('-').nth(1)?.parse().ok()
}

/// Tells a disk that is connected now apart from another one, and from itself after it was away.
///
/// Linux 6.8 has a number for each time that a disk is connected, and never uses one twice. An older Linux
/// gives such a number to another disk at once, so there the name of the disk has to come with it:
/// <https://man7.org/linux/man-pages/man2/statx.2.html>
#[cfg(target_os = "linux")]
pub(super) fn disk(folder: &File) -> Option<String> {
    use rustix::fs::{AtFlags, StatxFlags, statx};
    // NOTE: statx(2), `STATX_MNT_ID_UNIQUE`, which `rustix` has no name for.
    const UNIQUE: StatxFlags = StatxFlags::from_bits_retain(0x4000);
    let ask = |what| statx(folder, c"", AtFlags::EMPTY_PATH, what).ok();
    let is_told = |told: u32, what: StatxFlags| told & what.bits() != 0;
    if let Some(found) = ask(UNIQUE).filter(|found| is_told(found.stx_mask, UNIQUE)) {
        return Some(found.stx_mnt_id.to_string());
    }
    let name = name_of_udev(folder)?;
    let found = ask(StatxFlags::MNT_ID);
    let found = found.filter(|found| is_told(found.stx_mask, StatxFlags::MNT_ID));
    let number = found.map_or(0, |found| found.stx_mnt_id);
    Some(format!("{number}-{name}"))
}

/// Returns the UUID, or the number of a disk with FAT, as every desktop with Linux lists it.
/// <https://www.freedesktop.org/software/systemd/man/latest/udev.html>
#[cfg(target_os = "linux")]
fn name_of_udev(folder: &File) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    let number = folder.metadata().ok()?.dev();
    let mut names = Path::new("/dev/disk/by-uuid").read_dir().ok()?.flatten();
    let is_it = |path: &Path| path.metadata().is_ok_and(|disk| disk.rdev() == number);
    let name = names.find(|name| is_it(&name.path()))?.file_name();
    let is_plain = |name: &String| {
        name.chars()
            .all(|sign| sign.is_ascii_alphanumeric() || sign == '-')
    };
    name.into_string().ok().filter(is_plain)
}

/// Tells a disk that is connected now apart from another one. A copy of a whole disk looks the same.
#[cfg(target_os = "macos")]
pub(super) fn disk(folder: &File) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    let number = folder.metadata().ok()?.dev();
    // The number alone can belong to another disk soon.
    Some(format!("{number}-{}", uuid(folder)?))
}

/// Returns the name that a disk got when it was made. A copy of a whole disk has the same one.
/// <https://developer.apple.com/documentation/foundation/nsurlvolumeuuidstringkey>
#[cfg(target_os = "macos")]
fn uuid(folder: &File) -> Option<String> {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{NSArray, NSString, NSURL};
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;
    // The disk cannot go away while the folder is open, so this path leads to the same disk.
    let path = rustix::fs::getpath(folder).ok()?;
    let path = Path::new(OsStr::from_bytes(path.as_bytes()));
    autoreleasepool(|_| {
        // Only unsafe code can read the constant of Apple, so its name stands here.
        let key = NSString::from_str("NSURLVolumeUUIDStringKey");
        let folder = NSURL::from_directory_path(path)?;
        let found = folder.resourceValuesForKeys_error(&NSArray::from_slice(&[&*key]));
        let answer = found.ok()?.objectForKey(&key)?;
        Some(answer.downcast_ref::<NSString>()?.to_string())
    })
}

/// Tells a disk apart from another one, by the number that it got when it was made.
#[cfg(windows)]
pub(super) fn disk(folder: &File) -> Option<String> {
    let found = winapi_util::file::information(folder).ok()?;
    Some(found.volume_serial_number().to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::{disk, has_exact_moment, has_moment, of, open, says_little};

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
            ("2-1798671735000000000-8f2c", true),
            ("2", false),
        ] {
            assert_eq!(has_moment(identity), expected, "{identity}");
        }
    }

    /// Two disks with ext4 that were made in the same second have the same first folder.
    #[test]
    fn a_whole_second_needs_the_name_of_the_disk() {
        let around = tempfile::tempdir().unwrap();
        let folder = open(around.path()).unwrap();
        for (identity, is_little) in [
            ("2-1798671735000000000", true),
            ("2-1798671735000000000-8f2c", false),
            ("2-1798671735881472891", false),
            ("2-0-8f2c", true),
        ] {
            assert_eq!(says_little(&folder, identity), is_little, "{identity}");
        }
        assert!(!has_exact_moment("2-1798671735000000000-8f2c"));
    }

    /// The list of the system is right for the disk of the tests, when the system has such a list.
    #[cfg(target_os = "linux")]
    #[test]
    #[expect(clippy::disallowed_types, reason = "only another program can check it")]
    fn the_name_of_a_disk_is_the_one_that_the_system_tells() {
        let around = tempfile::tempdir().unwrap();
        let Some(name) = super::name_of_udev(&open(around.path()).unwrap()) else {
            return;
        };
        let mut findmnt = std::process::Command::new("findmnt");
        findmnt.args(["-n", "-o", "UUID", "-T"]).arg(around.path());
        let told = String::from_utf8(findmnt.output().unwrap().stdout).unwrap();
        assert_eq!(told.trim(), name);
    }
}
