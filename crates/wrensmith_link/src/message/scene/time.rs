// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A moment, in milliseconds since the begin of 1970 in UTC.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct UnixMillis(pub u64);

impl UnixMillis {
    /// Takes a time of the system. Returns nothing for 1970 and before, which a disk gives when it knows
    /// no time.
    #[must_use]
    pub fn of(time: SystemTime) -> Option<Self> {
        let since = time.duration_since(UNIX_EPOCH).ok()?;
        let millis = u64::try_from(since.as_millis()).ok()?;
        (millis > 0).then_some(Self(millis))
    }

    /// Returns it as a time of the system, when that can hold it.
    #[must_use]
    pub fn to_system(self) -> Option<SystemTime> {
        UNIX_EPOCH.checked_add(Duration::from_millis(self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, UNIX_EPOCH, UnixMillis};

    #[test]
    fn a_time_comes_back_to_the_millisecond() {
        let time = UNIX_EPOCH + Duration::from_micros(1_767_225_600_123_456);
        let millis = UnixMillis::of(time).expect("a time");
        assert_eq!(millis, UnixMillis(1_767_225_600_123));
        let back = millis.to_system().expect("a time");
        assert_eq!(
            time.duration_since(back).ok(),
            Some(Duration::from_micros(456))
        );
    }

    #[test]
    fn a_disk_that_knows_no_time_gives_none() {
        assert_eq!(UnixMillis::of(UNIX_EPOCH), None);
        let before = UNIX_EPOCH - Duration::from_hours(24);
        assert_eq!(UnixMillis::of(before), None);
    }
}
