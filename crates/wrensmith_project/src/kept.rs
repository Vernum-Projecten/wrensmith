// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lists of our own that the app can lose without harm to a project.

use std::io;
use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

use crate::document::{self, BrokenReason, Format, Found};

/// The first version of a list. Add an upgrade to the format of a list to change it.
pub(crate) const FIRST: Format = Format {
    upgrades: &[],
    needs: None,
};

/// A reason why a list that the app keeps could not be read.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ListError {
    /// Nothing in the file can be used. The next change sets it aside and starts a new one.
    #[error("{} is broken", .path.display())]
    Broken {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        #[source]
        reason: BrokenReason,
    },
    /// A newer Wrensmith wrote the file, so it is not used or changed.
    #[error("{} has version {version}, which is newer than this Wrensmith", .path.display())]
    Newer {
        /// The file.
        path: PathBuf,
        /// The version of the file.
        version: i64,
    },
    /// The file exists and cannot be read.
    #[error("{} cannot be read", .path.display())]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
}

/// Reads a list, or finds none.
pub(crate) fn read(path: &Path, format: Format) -> Result<Option<DocumentMut>, ListError> {
    let path = path.to_owned();
    match document::read(&path, format) {
        Found::Missing => Ok(None),
        Found::Usable(usable) => Ok(Some(usable.document)),
        Found::Broken { reason, .. } => Err(ListError::Broken { path, reason }),
        Found::Newer { version } => Err(ListError::Newer { path, version }),
        Found::Unreadable(source) => Err(ListError::Unreadable { path, source }),
    }
}
