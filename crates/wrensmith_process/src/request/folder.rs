// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use wrensmith_project::trust::TrustedProject;
use wrensmith_project::{PathError, ProjectRoot, readable};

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
    ///
    /// Many programs read settings from the folder that they run in, and Cargo and Git start
    /// others that such a setting names. So this asks for the proof that the user trusts it.
    #[must_use]
    pub fn project(project: &TrustedProject) -> Self {
        Self::root(project.root())
    }

    /// Runs the program in a folder inside a project.
    ///
    /// # Errors
    ///
    /// Returns [`PathError::Outside`] when the folder leaves the project, also through a link,
    /// and another [`PathError`] when the system cannot tell.
    pub fn inside_project(project: &TrustedProject, folder: &Path) -> Result<Self, PathError> {
        let root = project.root();
        Ok(Self::of(root, root.resolve(folder)?.absolute()))
    }

    /// Runs the program in a folder that belongs to no project.
    ///
    /// The compiler cannot see whether that is true. For a folder of a project use
    /// [`Folder::project`], which asks for the proof of trust.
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

    /// For a command of a project, which has a proof of its own.
    pub(super) fn root(root: &ProjectRoot) -> Self {
        Self::of(root, root.folder())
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
