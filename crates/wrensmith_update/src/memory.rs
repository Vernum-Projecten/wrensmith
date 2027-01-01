// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app remembers about updates from one start to the next.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use semver::Version;
use serde::{Deserialize, Serialize};
use wrensmith_project::{Access, save};

/// More than this file ever has.
const MOST: u64 = 64 * 1024;

/// The app asks by itself once in this time, and comes back so long after "later".
const PAUSE: Duration = Duration::from_hours(24);

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub(crate) struct Memory {
    /// When GitHub answered last.
    pub(crate) checked: Option<SystemTime>,
    /// The version that a person does not want, or that did not start on this computer.
    pub(crate) skipped: Option<Version>,
    /// The version that a person wants to hear about later, and since when.
    pub(crate) later: Option<(Version, SystemTime)>,
    /// The version that began to take its place.
    pub(crate) placing: Option<Version>,
}

impl Memory {
    /// Says whether a person wants to hear about this version when nobody asked.
    pub(crate) fn wants(&self, version: &Version, now: SystemTime) -> bool {
        let waits = self
            .later
            .as_ref()
            .is_some_and(|(later, since)| later == version && !is_over(*since, now));
        !waits && self.skipped.as_ref() != Some(version)
    }

    /// Forgets that a person did not want this version.
    pub(crate) fn wants_again(&mut self, version: &Version) {
        self.skipped.take_if(|skipped| skipped == version);
        self.later.take_if(|(later, _)| later == version);
    }

    pub(crate) fn is_due(&self, now: SystemTime) -> bool {
        self.checked.is_none_or(|checked| is_over(checked, now))
    }
}

/// A moment in the future comes from a clock that was wrong, so it counts as over.
fn is_over(since: SystemTime, now: SystemTime) -> bool {
    now.duration_since(since)
        .map_or(true, |passed| passed >= PAUSE)
}

/// The file with it.
#[derive(Debug)]
pub(crate) struct MemoryFile(PathBuf);

impl MemoryFile {
    pub(crate) fn in_folder(data: &Path) -> Self {
        Self(data.join("updates.json"))
    }

    /// Reads it. A file that is lost or broken only makes the app ask again.
    pub(crate) fn read(&self) -> Memory {
        let bytes = match fs::metadata(&self.0) {
            Ok(about) if about.len() > MOST => Err(io::ErrorKind::FileTooLarge.into()),
            Ok(_) => fs::read(&self.0),
            Err(error) => Err(error),
        };
        let read = match bytes {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Memory::default(),
            Err(error) => Err(error),
        };
        read.unwrap_or_else(|error| {
            tracing::warn!(%error, "what the app knew about updates is lost");
            Memory::default()
        })
    }

    pub(crate) fn write(&self, memory: &Memory) {
        let saved = serde_json::to_vec_pretty(memory)
            .map_err(io::Error::from)
            .and_then(|bytes| save(&self.0, &bytes, Access::OnlyUser).map_err(io::Error::other));
        // NOTE: our own design; a choice that is lost only makes the app ask again.
        if let Err(error) = saved {
            tracing::warn!(%error, "what the app knows about updates was not saved");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hours: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_hours(1000 + hours)
    }

    #[test]
    fn later_comes_back_after_a_day_and_a_skipped_version_does_not() {
        let new = Version::new(0, 2, 0);
        let later = Memory {
            later: Some((new.clone(), at(0))),
            ..Memory::default()
        };
        assert!(!later.wants(&new, at(23)));
        assert!(later.wants(&new, at(24)));
        assert!(later.wants(&Version::new(0, 2, 1), at(1)));
        let skipped = Memory {
            skipped: Some(new.clone()),
            ..Memory::default()
        };
        assert!(!skipped.wants(&new, at(1000)));
        assert!(skipped.wants(&Version::new(0, 2, 1), at(0)));
    }

    #[test]
    fn it_asks_once_a_day_also_after_a_wrong_clock() {
        let memory = Memory {
            checked: Some(at(10)),
            ..Memory::default()
        };
        assert!(!memory.is_due(at(33)));
        assert!(memory.is_due(at(34)));
        assert!(memory.is_due(at(9)));
        assert!(Memory::default().is_due(at(0)));
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]
    fn a_broken_file_is_an_empty_memory() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let file = MemoryFile::in_folder(folder.path());
        assert_eq!(file.read(), Memory::default());
        let memory = Memory {
            checked: Some(at(1)),
            skipped: Some("0.2.0-beta.1".parse()?),
            later: Some((Version::new(0, 3, 0), at(2))),
            placing: Some(Version::new(0, 4, 0)),
        };
        file.write(&memory);
        assert_eq!(file.read(), memory);
        fs::write(&file.0, "{\"checked\":")?;
        assert_eq!(file.read(), Memory::default());
        fs::write(&file.0, vec![b' '; 100_000])?;
        assert_eq!(file.read(), Memory::default());
        Ok(())
    }
}
