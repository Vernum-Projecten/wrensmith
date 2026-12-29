// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::time::SystemTime;

use crate::clock::timestamp;

/// The name of one run of the app, such as `20261229-101502-123-4711`.
///
/// It holds the time of the start in UTC and the number of the process. Sorting names sorts
/// them by time.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RunId(String);

impl RunId {
    /// Makes the id of the run that starts now in the process with this number.
    #[must_use]
    pub fn new(now: SystemTime, process: u32) -> Self {
        let now = timestamp(now).strftime("%Y%m%d-%H%M%S-%3f");
        Self(format!("{now}-{process}"))
    }

    /// Reads an id from the name of a file.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        let mut parts = name.split('-');
        let mut number = |length: Option<usize>| {
            parts.next().is_some_and(|part| {
                !part.is_empty()
                    && length.is_none_or(|length| part.len() == length)
                    && part.bytes().all(|byte| byte.is_ascii_digit())
            })
        };
        let shaped = number(Some(8)) && number(Some(6)) && number(Some(3)) && number(None);
        (shaped && parts.next().is_none()).then(|| Self(name.to_owned()))
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::RunId;

    #[test]
    fn an_id_has_the_time_and_can_be_read_back() {
        let time = SystemTime::UNIX_EPOCH + Duration::from_millis(1_798_539_302_123);
        let id = RunId::new(time, 4711);
        assert_eq!(id.to_string(), "20261229-101502-123-4711");
        assert_eq!(RunId::parse("20261229-101502-123-4711"), Some(id));
    }

    #[test]
    fn another_name_is_no_id() {
        for name in [
            "",
            "notes",
            "20261229-101502-123",
            "20261229-101502-123-",
            "20261229-101502-123-47-1",
            "2026122x-101502-123-47",
        ] {
            assert_eq!(RunId::parse(name), None, "{name}");
        }
    }
}
