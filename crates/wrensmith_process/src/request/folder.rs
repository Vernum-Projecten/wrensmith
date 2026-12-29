// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Component, Path, PathBuf};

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
    /// # Errors
    ///
    /// Returns [`RequestError::NotAbsolute`] when the path is not a full one.
    pub fn project(root: &Path) -> Result<Self, RequestError> {
        Self::inside_project(root, root)
    }

    /// Runs the program in a folder inside a project.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError::NotAbsolute`] when a path is not a full one, and
    /// [`RequestError::OutsideProject`] when the folder lies somewhere else.
    pub fn inside_project(root: &Path, folder: &Path) -> Result<Self, RequestError> {
        for path in [root, folder] {
            if !path.is_absolute() {
                return Err(RequestError::NotAbsolute(path.into()));
            }
        }
        let goes_up = folder.components().any(|part| part == Component::ParentDir);
        if goes_up || !folder.starts_with(root) {
            return Err(RequestError::OutsideProject {
                folder: folder.into(),
                project: root.into(),
            });
        }
        Ok(Self {
            path: folder.into(),
            project: Some(root.into()),
        })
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

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn project_root(&self) -> Option<&Path> {
        self.project.as_deref()
    }
}
