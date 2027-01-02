// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wrensmith_project::trust::FolderMark;
use wrensmith_project::{PathError, ProjectRoot};

/// The folder of a project that the person trusted, on its way to the engine.
///
/// It is in the form of the system, because the name of a folder may be no Unicode.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "Sent", into = "Sent")]
pub struct ProjectFolder {
    path: PathBuf,
    /// Tells it apart from another one in its place.
    mark: FolderMark,
}

#[derive(Deserialize, Serialize)]
struct Sent {
    path: OsString,
    mark: FolderMark,
}

/// The folder of a project has to be a complete path.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the folder of the project is no complete path")]
pub struct NotAbsolute;

impl ProjectFolder {
    /// Takes a folder with the mark that it had when the person trusted it.
    ///
    /// # Errors
    ///
    /// Returns [`NotAbsolute`] when it is no complete path.
    pub fn new(path: impl Into<PathBuf>, mark: FolderMark) -> Result<Self, NotAbsolute> {
        let path = path.into();
        if path.is_absolute() {
            Ok(Self { path, mark })
        } else {
            Err(NotAbsolute)
        }
    }

    /// Opens the project in the process that got this. Its files come from the trusted folder only.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder is missing or cannot be read, and with
    /// [`WrongFolder`](wrensmith_project::WrongFolder) when it is not in its place.
    pub fn open(&self) -> Result<ProjectRoot, PathError> {
        ProjectRoot::open(&self.path)?.trusted(self.mark.clone())
    }

    /// Returns what stays the same when the folder moves on its disk. Nothing on a disk that says too little for that.
    #[must_use]
    pub fn identity(&self) -> Option<&str> {
        self.mark.lasts().then(|| self.mark.as_str())
    }

    /// Returns the folder, to show it.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl TryFrom<Sent> for ProjectFolder {
    type Error = NotAbsolute;

    fn try_from(sent: Sent) -> Result<Self, NotAbsolute> {
        Self::new(sent.path, sent.mark)
    }
}

impl From<ProjectFolder> for Sent {
    fn from(folder: ProjectFolder) -> Self {
        Self {
            path: folder.path.into(),
            mark: folder.mark,
        }
    }
}
