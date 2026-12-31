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

/// Opens a folder as [`hold`] does, when it lies on the disk of the folder around it.
#[cfg(unix)]
pub(crate) fn hold_beside_its_parent(folder: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, fstat, openat};
    let name = folder.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let around = folder.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let around = if around.as_os_str().is_empty() {
        Path::new(".")
    } else {
        around
    };
    let around = File::open(around)?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let folder: File = openat(&around, name, flags, Mode::empty())?.into();
    if fstat(&folder)?.st_dev == fstat(&around)?.st_dev {
        Ok(folder)
    } else {
        Err(io::ErrorKind::CrossesDevices.into())
    }
}

/// Opens a folder as [`hold`] does, and no other disk that Windows shows there. For the system that is a link:
/// <https://learn.microsoft.com/en-us/windows/win32/fileio/volume-mount-points>
#[cfg(windows)]
pub(crate) fn hold_beside_its_parent(folder: &Path) -> io::Result<File> {
    if is_a_disk(folder) {
        return Err(io::ErrorKind::CrossesDevices.into());
    }
    let folder = hold(folder)?;
    // Windows opens a link itself.
    if folder.metadata()?.is_dir() {
        Ok(folder)
    } else {
        Err(io::ErrorKind::NotADirectory.into())
    }
}

/// Says whether Windows shows a whole disk at this folder. For the system that looks like a link, but it
/// belongs to the path.
/// <https://learn.microsoft.com/en-us/windows/win32/fileio/volume-mount-points>
#[cfg(windows)]
pub(super) fn is_a_disk(folder: &Path) -> bool {
    let target = folder.read_link().ok();
    let target = target.as_deref().and_then(Path::to_str);
    target.is_some_and(is_name_of_a_disk)
}

/// A whole disk at a folder looks like any other folder.
#[cfg(unix)]
pub(super) const fn is_a_disk(_folder: &Path) -> bool {
    false
}

/// Says whether the target of a link is a whole disk and nothing in it, such as
/// `\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}\`.
/// <https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-volume>
#[cfg(any(windows, test))]
fn is_name_of_a_disk(target: &str) -> bool {
    let name = target.strip_prefix(r"\\?\Volume{");
    let name = name.and_then(|name| name.strip_suffix(r"}\"));
    name.is_some_and(|name| {
        let parts = name.split('-');
        parts.map(str::len).eq([8, 4, 4, 4, 12])
            && name
                .chars()
                .all(|sign| sign.is_ascii_hexdigit() || sign == '-')
    })
}

/// Returns the number of a folder on its disk with the moment when it was made, because a disk gives the
/// number of a deleted folder to a new one. A copy can have both, so the disk has to come with it.
///
/// On FAT and exFAT of Linux the number alone counts, as long as somebody holds the folder. There exFAT
/// takes the moment when a file was last moved into the folder for the one when it was made, and FAT counts
/// it in steps of 10 milliseconds:
/// <https://github.com/torvalds/linux/blob/v7.0/fs/exfat/namei.c#L1271>
/// <https://github.com/torvalds/linux/blob/v7.0/fs/fat/misc.c>
#[cfg(unix)]
pub(super) fn of(folder: &File) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    let found = folder.metadata().ok()?;
    let has_no_moment = cfg!(target_os = "linux") && is_fat(folder);
    let made = if has_no_moment { 0 } else { made(&found) };
    Some(format!("{}-{made}", found.ino()))
}

/// Returns what [`of`] does, for the next start of the app too.
///
/// Linux makes up the number of a folder on FAT each time that it reads the folder. So there only the moment
/// counts, and the number only for the first folder of FAT, which has none:
/// <https://github.com/torvalds/linux/blob/v7.0/fs/fat/inode.c>
#[cfg(unix)]
pub(super) fn for_later(folder: &File) -> Option<String> {
    let made = made(&folder.metadata().ok()?);
    let is_made_up = cfg!(target_os = "linux") && made != 0 && is_fat(folder);
    if is_made_up {
        Some(format!("0-{made}"))
    } else {
        of(folder)
    }
}

#[cfg(windows)]
pub(super) use of as for_later;

/// Returns the moment when it was made, or 0 when the disk does not say it.
#[cfg(unix)]
fn made(found: &std::fs::Metadata) -> u128 {
    let made = found.created().ok();
    let made = made.and_then(|made| made.duration_since(std::time::UNIX_EPOCH).ok());
    made.map_or(0, |made| made.as_nanos())
}

/// Returns the number of a folder on its disk with the moment when it was made, because a disk gives the
/// number of a deleted folder to a new one. Both count on their own disk only:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information>
#[cfg(windows)]
pub(super) fn of(folder: &File) -> Option<String> {
    let found = winapi_util::file::information(folder).ok()?;
    let made = found.creation_time().unwrap_or(0);
    Some(format!("{}-{made}", found.file_index()))
}

/// Returns a name of the disk that stays the same after a new start of the computer, or nothing when the
/// disk says too little to know a folder on it again.
///
/// The name of a disk with FAT is a small number, which somebody can give to another one.
#[cfg(unix)]
pub(super) fn lasting_disk(folder: &File, number: &str) -> Option<String> {
    let says_enough = has_moment(number) && !is_fat(folder);
    says_enough.then(|| uuid(folder)).flatten()
}

/// Returns the number that a disk got when it was made. A copy of a whole disk has the same one.
#[cfg(windows)]
pub(super) fn lasting_disk(folder: &File, _number: &str) -> Option<String> {
    connection(folder)
}

/// Returns the UUID of the disk.
///
/// Linux folds it into `f_fsid` for these kinds. ZFS has a random number of its own for each file system in
/// a pool there, which it keeps on the disk. Others, such as XFS, put the number of the device there,
/// which another disk can get, and so the list of the system has to tell it. `FS_IOC_GETFSUUID` tells it
/// from Linux 6.9 on, but only unsafe code can ask that.
/// <https://github.com/torvalds/linux/blob/v6.12/fs/ext4/super.c>
/// <https://github.com/torvalds/linux/blob/v6.12/fs/btrfs/super.c>
/// <https://github.com/torvalds/linux/blob/v6.12/mm/shmem.c>
/// <https://github.com/openzfs/zfs/blob/zfs-2.3.4/module/os/linux/zfs/zfs_vfsops.c>
#[cfg(target_os = "linux")]
fn uuid(folder: &File) -> Option<String> {
    // NOTE: statfs(2) of Linux, `EXT4_SUPER_MAGIC`, `BTRFS_SUPER_MAGIC` and `TMPFS_MAGIC`. The one of ZFS is
    // `ZFS_SUPER_MAGIC` of OpenZFS.
    const EXT: rustix::fs::FsWord = 0xef53;
    const BTRFS: rustix::fs::FsWord = 0x9123_683e;
    const MEMORY: rustix::fs::FsWord = 0x0102_1994;
    const ZFS: rustix::fs::FsWord = 0x2fc1_2fc1;
    let kind = rustix::fs::fstatfs(folder).ok()?.f_type;
    if ![EXT, BTRFS, MEMORY, ZFS].contains(&kind) {
        return name_of_udev(folder);
    }
    let name = rustix::fs::fstatvfs(folder).ok()?.f_fsid;
    (name != 0).then(|| format!("{name:x}"))
}

/// Returns the UUID as every desktop with Linux lists it.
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

/// Returns the UUID of the disk. A copy of a whole disk has the same one.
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
        [&b"msdos"[..], b"exfat"].contains(&&*text(&disk.f_fstypename))
    })
}

/// Reads a text that ends with a zero.
#[cfg(target_os = "macos")]
fn text(signs: &[std::ffi::c_char]) -> Vec<u8> {
    let signs = signs.iter().map(|sign| sign.cast_unsigned());
    signs.take_while(|sign| *sign != 0).collect()
}

/// Says whether the disk knows when the folder was made.
///
/// FAT counts its years from 1980, so the beginning of that year stands for a moment that it does not know:
/// <https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-dosdatetimetofiletime>
#[cfg(unix)]
fn has_moment(number: &str) -> bool {
    /// The third day of 1980 in nanoseconds since 1970, because the disk has the time of its place.
    const KNOWN_FROM: u128 = 315_705_600_000_000_000;
    let made = number.split_once('-').map(|(_, made)| made.parse::<u128>());
    made.is_some_and(|made| made.is_ok_and(|made| made >= KNOWN_FROM))
}

/// Tells a disk that is connected now apart from any other one, and from itself after it was away.
///
/// Linux 6.8 has a number for each time that a disk is connected, and never uses one twice. An older Linux
/// gives its numbers to the next disk at once, so there nothing tells two disks with FAT apart. On another
/// disk the number and the moment of the folder still differ.
/// <https://man7.org/linux/man-pages/man2/statx.2.html>
#[cfg(target_os = "linux")]
pub(super) fn connection(folder: &File) -> Option<String> {
    use rustix::fs::{AtFlags, StatxFlags, statx};
    use std::os::unix::fs::MetadataExt as _;
    // NOTE: statx(2), `STATX_MNT_ID_UNIQUE`, which `rustix` has no name for.
    const UNIQUE: StatxFlags = StatxFlags::from_bits_retain(0x4000);
    let found = statx(folder, c"", AtFlags::EMPTY_PATH, UNIQUE).ok();
    let found = found.filter(|found| found.stx_mask & UNIQUE.bits() != 0);
    match found {
        Some(found) => Some(found.stx_mnt_id.to_string()),
        None if is_fat(folder) => None,
        None => Some(format!("0-{}", folder.metadata().ok()?.dev())),
    }
}

/// Tells a disk that is connected now apart from any other one, and from itself after it was away.
///
/// macOS makes a file in `/dev` for each disk that somebody connects. The next disk gets the same name, and a
/// file with another number.
/// NOTE: tried with macOS 27.2; no page of Apple promises it, and another number only asks once more.
#[cfg(target_os = "macos")]
pub(super) fn connection(folder: &File) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::MetadataExt as _;
    let number = folder.metadata().ok()?.dev();
    let from = text(&rustix::fs::fstatfs(folder).ok()?.f_mntfromname);
    let file = Path::new(OsStr::from_bytes(&from));
    let file = file.starts_with("/dev").then(|| file.metadata().ok());
    match file.flatten() {
        Some(file) => Some(format!("{number}-{}", file.ino())),
        None if is_fat(folder) => None,
        // A disk of a network has no such file.
        None => Some(number.to_string()),
    }
}

/// Returns the number that a disk got when it was made. Without one nothing tells two disks apart.
#[cfg(windows)]
pub(super) fn connection(folder: &File) -> Option<String> {
    let found = winapi_util::file::information(folder).ok()?;
    let number = found.volume_serial_number();
    (number != 0).then(|| number.to_string())
}

/// Says whether an error means that the folder is there and nobody can look into it now.
pub(super) fn is_closed(error: &io::Error) -> bool {
    // NOTE: `EMFILE` and `ENFILE`, or `ERROR_TOO_MANY_OPEN_FILES` and `ERROR_SHARING_VIOLATION`.
    const FOR_NOW: [i32; 2] = if cfg!(windows) { [4, 32] } else { [24, 23] };
    let is_for_now = error
        .raw_os_error()
        .is_some_and(|code| FOR_NOW.contains(&code));
    is_for_now || error.kind() == io::ErrorKind::PermissionDenied
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{connection, is_closed, is_name_of_a_disk, lasting_disk, of, open};

    /// A person who has very many files open would otherwise hear that the disk is away.
    #[test]
    fn too_many_open_files_do_not_mean_that_the_folder_is_away() {
        #[cfg(unix)]
        let for_now = [rustix::io::Errno::MFILE, rustix::io::Errno::NFILE].map(io::Error::from);
        #[cfg(windows)]
        let for_now = [4, 32].map(io::Error::from_raw_os_error);
        for error in for_now {
            assert!(is_closed(&error), "{error}");
        }
        assert!(is_closed(&io::ErrorKind::PermissionDenied.into()));
        assert!(!is_closed(&io::ErrorKind::NotFound.into()));
    }

    /// The disk with the folder for tests is a usual one. On macOS this also shows that the name of the
    /// question to Apple is right, and that the disk has a file in `/dev`.
    #[test]
    fn a_usual_disk_says_enough() {
        let around = tempfile::tempdir().unwrap();
        let folder = open(around.path()).unwrap();
        let number = of(&folder).unwrap();
        let name = lasting_disk(&folder, &number).unwrap();
        let connection = connection(&folder).unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(name.split('-').count(), 5);
            assert_eq!(connection.split('-').count(), 2);
        }
    }

    /// These are from real disks, connected with macOS.
    #[cfg(unix)]
    #[test]
    fn a_disk_that_does_not_know_a_moment_says_too_little() {
        let around = tempfile::tempdir().unwrap();
        let folder = open(around.path()).unwrap();
        for (number, expected) in [
            ("5-0", false),
            ("1-315529200000000000", false),
            ("892156218-1798644222881472891", true),
            ("2", false),
        ] {
            let name = lasting_disk(&folder, number);
            assert_eq!(name.is_some(), expected, "{number}");
        }
    }

    #[test]
    fn only_a_whole_disk_is_no_link() {
        for (target, expected) in [
            (r"\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}\", true),
            (r"\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}", false),
            (r"\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}\a", false),
            (
                r"\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}\a}\",
                false,
            ),
            (r"\??\Volume{b75e2c83-0000-0000-0000-602f00000000}\", false),
            (r"\\Volume{b75e2c83-0000-0000-0000-602f00000000}\", false),
            (r"..\Volume{b75e2c83-0000-0000-0000-602f00000000}\", false),
            (r"\\?\Volume{x}\", false),
            (r"\\?\Volume{........-0000-0000-0000-602f00000000}\", false),
            (r"Volume{x}", false),
            (r"\\?\C:\game", false),
            ("", false),
        ] {
            assert_eq!(is_name_of_a_disk(target), expected, "{target}");
        }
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
