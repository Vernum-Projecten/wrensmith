// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wrensmith_project::{PathError, ProjectRoot};

/// The folder of a project on its way to the engine.
///
/// It is in the form of the system, because the name of a folder may be no Unicode.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "OsString", into = "OsString")]
pub struct ProjectFolder(PathBuf);

/// The folder of a project has to be a complete path.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the folder of the project is no complete path")]
pub struct NotAbsolute;

impl ProjectFolder {
    /// Opens the project in the process that got this.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder is missing or cannot be read.
    pub fn open(&self) -> Result<ProjectRoot, PathError> {
        ProjectRoot::open(&self.0)
    }

    /// Returns the folder, to show it.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl From<&ProjectRoot> for ProjectFolder {
    fn from(project: &ProjectRoot) -> Self {
        Self(project.folder().to_owned())
    }
}

impl TryFrom<OsString> for ProjectFolder {
    type Error = NotAbsolute;

    fn try_from(folder: OsString) -> Result<Self, NotAbsolute> {
        let folder = PathBuf::from(folder);
        if folder.is_absolute() {
            Ok(Self(folder))
        } else {
            Err(NotAbsolute)
        }
    }
}

impl From<ProjectFolder> for OsString {
    fn from(folder: ProjectFolder) -> Self {
        folder.0.into()
    }
}
