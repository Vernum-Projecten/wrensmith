// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use wrensmith_project::{PathError, ProjectRoot};

use super::readable::readable;
use super::word::RequestError;

/// Is the folder that a program runs in.
///
/// A folder of a project also says where programs are never looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    path: PathBuf,
    project: Option<PathBuf>,
}

impl Folder {
    /// Runs the program in the root of a project.
    #[must_use]
    pub fn project(root: &ProjectRoot) -> Self {
        Self::of(root, root.folder())
    }

    /// Runs the program in a folder inside a project.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::Outside`] when the folder leaves the project, also through a link,
    /// and another [`PathError`] when the system cannot tell.
    pub fn inside_project(root: &ProjectRoot, folder: &Path) -> Result<Self, PathError> {
        Ok(Self::of(root, root.resolve(folder)?.absolute()))
    }

    /// Runs the program in a folder that belongs to no project.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError::NotAbsolute`] when the path is not a full one.
    pub fn elsewhere(path: &Path) -> Result<Self, RequestError> {
        if path.is_absolute() {
            Ok(Self {
                path: path.into(),
                project: None,
            })
        } else {
            Err(RequestError::NotAbsolute(path.into()))
        }
    }

    fn of(root: &ProjectRoot, folder: &Path) -> Self {
        Self {
            path: readable(folder).into_owned(),
            project: Some(root.folder().into()),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn project_root(&self) -> Option<&Path> {
        self.project.as_deref()
    }
}
