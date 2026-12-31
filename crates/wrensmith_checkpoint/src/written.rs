// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};

use serde::{Deserialize, Serialize};

/// A name as it stands in our files.
///
/// Linux and Windows allow names that are no text. Those are kept as numbers, so they come back.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(untagged)]
pub(crate) enum Written {
    Text(String),
    Numbers(Vec<u16>),
}

impl From<&OsStr> for Written {
    fn from(name: &OsStr) -> Self {
        name.to_str().map_or_else(
            || Self::Numbers(numbers(name)),
            |text| Self::Text(text.into()),
        )
    }
}

impl Written {
    /// Returns the name, or nothing when this system can have no such name.
    pub(crate) fn name(&self) -> Option<OsString> {
        match self {
            Self::Text(text) => Some(text.into()),
            Self::Numbers(numbers) => name(numbers),
        }
    }
}

#[cfg(unix)]
fn numbers(name: &OsStr) -> Vec<u16> {
    use std::os::unix::ffi::OsStrExt as _;
    name.as_bytes().iter().copied().map(u16::from).collect()
}

#[cfg(unix)]
fn name(numbers: &[u16]) -> Option<OsString> {
    use std::os::unix::ffi::OsStringExt as _;
    let bytes: Result<Vec<u8>, _> = numbers.iter().copied().map(u8::try_from).collect();
    bytes.ok().map(OsString::from_vec)
}

#[cfg(windows)]
fn numbers(name: &OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt as _;
    name.encode_wide().collect()
}

#[cfg(windows)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the other systems can refuse a number"
)]
fn name(numbers: &[u16]) -> Option<OsString> {
    use std::os::windows::ffi::OsStringExt as _;
    Some(OsString::from_wide(numbers))
}
