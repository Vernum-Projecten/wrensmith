// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::Metadata;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// FAT keeps the moment of a change in steps of two seconds.
const COARSEST: Duration = Duration::from_secs(2);

/// In so many nanoseconds a program empties a small file and fills it again.
const SAVES: i128 = 20_000_000;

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
    /// The number of the file on its disk. It is 0 on Windows, which tells it only for a file that is
    /// open.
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
        ages.iter().any(|age| (0..SAVES).contains(age))
    }
}

fn nanoseconds(moment: SystemTime) -> i128 {
    let count = |time: Duration| i128::try_from(time.as_nanos()).unwrap_or(i128::MAX);
    match moment.duration_since(UNIX_EPOCH) {
        Ok(after) => count(after),
        Err(before) => count(before.duration()).saturating_neg(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
