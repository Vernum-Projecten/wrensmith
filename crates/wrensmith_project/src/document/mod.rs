// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! TOML files with a version, changed so that everything we do not know stays.

mod change;
pub(crate) mod formats;
#[cfg(test)]
mod tests;
pub(crate) mod text;

use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;

use toml_edit::{DocumentMut, Item};

pub use change::{ChangeError, Changed};
pub(crate) use change::{Edit, change, change_unusable};
use text::Text;

/// The key of the version in every file of ours.
const VERSION: &str = "version";

/// No file of ours comes near this. It keeps a damaged or hostile file from filling memory.
const LARGEST: u64 = 4 * 1024 * 1024;

/// Changes a document of one version into the next. It does not touch the version itself.
type Upgrade = fn(&mut DocumentMut);

/// The versions of one kind of file. The current one is one more than the upgrades.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Format {
    /// The first turns version 1 into 2, the next 2 into 3.
    pub(crate) upgrades: &'static [Upgrade],
    /// A text without which the file says nothing, so that it counts as broken.
    pub(crate) needs: Option<&'static str>,
}

impl Format {
    fn current(self) -> i64 {
        i64::try_from(self.upgrades.len())
            .unwrap_or(i64::MAX)
            .saturating_add(1)
    }
}

/// What is wrong with a file that cannot be used at all.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum BrokenReason {
    /// The file holds something else than text in UTF-8.
    #[error("it is not a text file in UTF-8")]
    NotText(#[source] std::str::Utf8Error),
    /// The text is not TOML.
    #[error("line {line}: {message}")]
    Syntax {
        /// The line of the mistake, counted from 1.
        line: usize,
        /// What the TOML library says, in English. It holds nothing of the file.
        message: String,
    },
    /// Something is missing without which the file says nothing.
    #[error("`{0}` is missing, or is not a text")]
    Lacks(&'static str),
    /// `version` is there and is not a number from 1.
    #[error("`version` is not a whole number from 1")]
    Version,
}

/// What stands at the place of a file.
#[derive(Debug)]
pub(crate) enum Found {
    Missing,
    /// The document, brought to the current version in memory only.
    Usable(Usable),
    Broken {
        reason: BrokenReason,
        bytes: Vec<u8>,
    },
    Newer {
        version: i64,
    },
    Unreadable(io::Error),
}

#[derive(Debug)]
pub(crate) struct Usable {
    pub(crate) document: DocumentMut,
    text: Text,
    bytes: Vec<u8>,
    /// The version in the file, before it was brought up to date.
    version: i64,
}

/// Reads a file. This never changes it.
pub(crate) fn read(path: &Path, format: Format) -> Found {
    match read_bytes(path) {
        Ok(Some(bytes)) => parse(bytes, format),
        Ok(None) => Found::Missing,
        Err(error) => Found::Unreadable(error),
    }
}

/// Says whether a path that the system did not find can still come into being.
///
/// Windows also answers "not found" when a file stands where a folder has to be. macOS and
/// Linux call that an error themselves.
///
/// # Errors
///
/// Returns an error when a file is in the way.
pub(crate) fn nothing_is_there(path: &Path) -> io::Result<()> {
    let nearest = path
        .ancestors()
        .skip(1)
        .find_map(|place| place.metadata().ok());
    if nearest.is_some_and(|found| !found.is_dir()) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(())
}

/// Reads a file of a limited size, or finds none.
fn read_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let metadata = match path.metadata() {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return nothing_is_there(path).map(|()| None);
        }
        Err(error) => return Err(error),
    };
    // Opening a pipe or a device could wait for ever.
    if metadata.is_dir() {
        return Err(io::ErrorKind::IsADirectory.into());
    }
    if !metadata.is_file() {
        return Err(io::Error::other("it is not a file"));
    }
    let mut bytes = Vec::new();
    let beyond = LARGEST.saturating_add(1);
    File::open(path)?.take(beyond).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length <= LARGEST) {
        Ok(Some(bytes))
    } else {
        Err(io::ErrorKind::FileTooLarge.into())
    }
}

fn parse(bytes: Vec<u8>, format: Format) -> Found {
    let (mut document, text) = match text::parse(&bytes) {
        Ok(parsed) => parsed,
        Err(reason) => return Found::Broken { reason, bytes },
    };
    // A file that a person made by hand may lack the version. It counts as the first one, so
    // every later upgrade still finds the old names in it.
    let version = match document.get(VERSION).map(Item::as_integer) {
        None => 1,
        Some(Some(version)) if version >= 1 => version,
        Some(_) => {
            let reason = BrokenReason::Version;
            return Found::Broken { reason, bytes };
        }
    };
    if version > format.current() {
        return Found::Newer { version };
    }
    let done = usize::try_from(version.saturating_sub(1)).unwrap_or(usize::MAX);
    for upgrade in format.upgrades.iter().skip(done) {
        upgrade(&mut document);
    }
    if let Some(name) = format.needs
        && document.get(name).and_then(Item::as_str).is_none()
    {
        let reason = BrokenReason::Lacks(name);
        return Found::Broken { reason, bytes };
    }
    Found::Usable(Usable {
        document,
        text,
        bytes,
        version,
    })
}
