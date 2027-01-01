// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::Metadata;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// FAT keeps the moment of a change in steps of two seconds.
const COARSEST: Duration = Duration::from_secs(2);

/// In so many nanoseconds a program empties a small file and fills it again.
const SAVES: i128 = 20_000_000;

/// An empty file is most likely in the middle of that, so it has longer on a busy computer.
const FILLS: i128 = 500_000_000;

/// What the system says about a file without reading it, to notice a change.
///
/// On macOS and Linux each change of the content changes this, and no program can set `changed` back.
/// On Windows and FAT a program can change a file and give it its old time again. So whoever takes a file away
/// compares the content.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Stamp {
    /// The size in bytes.
    pub size: u64,
    /// Nanoseconds since 1970.
    modified: i128,
    /// The same for any change, also of the name or the rights. On Windows this is when the file was
    /// made, because the standard library does not tell the other moment there.
    changed: i128,
    /// The number of the file on its disk, or 0 when it is not known. On Windows only [`Stamp::at`] asks
    /// for it.
    number: u64,
}

impl Stamp {
    /// Takes the stamp from what the system said.
    #[cfg(unix)]
    #[must_use]
    pub fn of(found: &Metadata) -> Self {
        use std::os::unix::fs::MetadataExt as _;
        let nanoseconds = |seconds: i64, rest: i64| {
            i128::from(seconds)
                .saturating_mul(1_000_000_000)
                .saturating_add(rest.into())
        };
        Self {
            size: found.len(),
            modified: nanoseconds(found.mtime(), found.mtime_nsec()),
            changed: nanoseconds(found.ctime(), found.ctime_nsec()),
            number: found.ino(),
        }
    }

    /// Takes the stamp from what the system said.
    #[cfg(windows)]
    #[must_use]
    pub fn of(found: &Metadata) -> Self {
        let since = |moment: std::io::Result<SystemTime>| moment.map_or(0, nanoseconds);
        Self {
            size: found.len(),
            modified: since(found.modified()),
            changed: since(found.created()),
            number: 0,
        }
    }

    /// Takes the stamp of the file at a path, with what the system said about it.
    ///
    /// It notices that another file got this name. On Windows that costs opening the file once more, and
    /// [`Stamp::of`] cannot tell two files that were made and changed in one moment apart.
    #[must_use]
    pub fn at(path: &Path, found: &Metadata) -> Self {
        Self {
            number: number(path, found),
            ..Self::of(found)
        }
    }

    /// Says whether this is still the same file, and nobody changed it since `before`.
    ///
    /// Without a number nobody knows, so the answer is no.
    #[must_use]
    pub fn is_unchanged_since(&self, before: &Self) -> bool {
        self.number != 0 && self == before
    }

    /// Says whether this is still the same file with the same content, as far as the system tells without reading.
    ///
    /// Another name, other rights and a mark of the system do not count, unlike in [`Stamp::is_unchanged_since`].
    #[must_use]
    pub fn is_same_file_as(&self, before: &Self) -> bool {
        (self.number, self.size, self.modified) == (before.number, before.size, before.modified)
    }

    /// Says whether a later change of the file would show in the stamp.
    ///
    /// A change in the same moment as the last one does not. Git has the same problem:
    /// <https://git-scm.com/docs/racy-git>
    #[must_use]
    pub fn is_settled(&self, now: SystemTime) -> bool {
        let last = nanoseconds(now.checked_sub(COARSEST).unwrap_or(UNIX_EPOCH));
        self.modified < last && self.changed < last
    }

    /// Says whether the file changed so short ago that a program can still be in the middle of a save.
    ///
    /// Many empty the file first and write then. A moment that is still to come says nothing, because the
    /// clock of a disk on the network can be another one.
    #[must_use]
    pub fn is_just_written(&self, now: SystemTime) -> bool {
        let now = nanoseconds(now);
        let ages = [self.modified, self.changed].map(|moment| now.saturating_sub(moment));
        let takes = if self.size == 0 { FILLS } else { SAVES };
        ages.iter().any(|age| (0..takes).contains(age))
    }
}

/// Says whether the disk of a folder gives each file a number that no other one gets.
///
/// Windows has none for FAT and exFAT. It tells the place of the entry in the folder there, and a file that
/// moves over another one gets the place of that one:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information>
#[cfg(windows)]
#[must_use]
pub fn has_numbers_of_files(folder: &Path) -> bool {
    let Some(disk) = folder
        .to_str()
        .and_then(|folder| winsafe::GetVolumePathName(folder).ok())
    else {
        return false;
    };
    let mut kind = String::new();
    let asked = winsafe::GetVolumeInformation(Some(&disk), None, None, None, None, Some(&mut kind));
    asked.is_ok() && ["NTFS", "ReFS"].contains(&kind.as_str())
}

/// Says whether the disk of a folder gives each file a number that no other one gets.
///
/// macOS and Linux tell a number for every disk. FAT and exFAT keep none, so another file can get one that was
/// free, and it can change when the disk is connected again. Whoever trusts the number there first asks
/// whether the marks of the disk are sure.
#[cfg(unix)]
#[must_use]
pub const fn has_numbers_of_files(_folder: &Path) -> bool {
    true
}

#[cfg(unix)]
fn number(_path: &Path, found: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(found)
}

/// Opens the file without the right to read it, so that nothing is in the way, and follows no link:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew>
#[cfg(windows)]
fn number(path: &Path, _found: &Metadata) -> u64 {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path);
    let found = file.and_then(|file| winapi_util::file::information(&file));
    // NOTE: Microsoft, MS-FSCC 2.1.9; a disk without numbers says 0, and all ones stand for a file that has
    // none of its own, which ReFS can say.
    let number = found.map_or(0, |found| found.file_index());
    if number == u64::MAX { 0 } else { number }
}

fn nanoseconds(moment: SystemTime) -> i128 {
    let count = |time: Duration| i128::try_from(time.as_nanos()).unwrap_or(i128::MAX);
    match moment.duration_since(UNIX_EPOCH) {
        Ok(after) => count(after),
        Err(before) => count(before.duration()).saturating_neg(),
    }
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test may fail with an assertion or with an error"
)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_a_number_is_never_unchanged() {
        let stamp = |number| Stamp {
            size: 1,
            modified: 1,
            changed: 1,
            number,
        };
        assert!(stamp(7).is_unchanged_since(&stamp(7)));
        assert!(!stamp(7).is_unchanged_since(&stamp(8)));
        assert!(!stamp(0).is_unchanged_since(&stamp(0)));
    }

    #[test]
    fn a_file_stays_the_same_with_another_name_and_not_with_other_bytes() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("app");
        let stamp =
            |path: &Path| Ok::<_, std::io::Error>(Stamp::at(path, &path.symlink_metadata()?));
        std::fs::write(&path, "one")?;
        let before = stamp(&path)?;
        let moved = folder.path().join("moved");
        std::fs::rename(&path, &moved)?;
        assert!(stamp(&moved)?.is_same_file_as(&before));
        std::fs::write(&path, "two")?;
        assert!(!stamp(&path)?.is_same_file_as(&before));
        std::fs::write(&moved, "more")?;
        assert!(!stamp(&moved)?.is_same_file_as(&before));
        Ok(())
    }

    #[test]
    fn two_files_have_two_numbers() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let stamp = |name: &str| {
            let path = folder.path().join(name);
            std::fs::write(&path, name)?;
            Ok::<_, std::io::Error>(Stamp::at(&path, &path.symlink_metadata()?))
        };
        let (one, other) = (stamp("a")?, stamp("b")?);
        assert!(has_numbers_of_files(folder.path()));
        assert!(one.number != 0 && other.number != 0 && one.number != other.number);
        Ok(())
    }

    /// A program can change a file twice in one moment, and the stamp stays the same.
    #[test]
    fn a_fresh_stamp_is_not_believed() {
        let now = SystemTime::now();
        let stamp = |modified, changed| Stamp {
            size: 1,
            modified: nanoseconds(modified),
            changed: nanoseconds(changed),
            number: 1,
        };
        let old = now - Duration::from_secs(10);
        assert!(stamp(old, old).is_settled(now));
        assert!(!stamp(now, old).is_settled(now));
        // Somebody set the time back, and the system knows when.
        assert!(!stamp(old, now).is_settled(now));
        assert!(!stamp(now - Duration::from_secs(1), old).is_settled(now));
    }
}
