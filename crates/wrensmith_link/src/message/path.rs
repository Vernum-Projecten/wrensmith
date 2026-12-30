// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::Component;

use serde::{Deserialize, Serialize};
use wrensmith_project::{PathError, ProjectPath, ProjectRoot};

/// The most bytes in a path.
const LONGEST: usize = 4096;

/// A file or folder of the project on its way between the processes, with `/` between names.
///
/// The one who gets it calls [`resolve`](Self::resolve) before it touches a file. Only that
/// follows the links and proves that the path stays in the project.
#[derive(Clone, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct PathInProject(String);

/// A path cannot go to the other process.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum PathInProjectError {
    /// It names no place inside the project.
    #[error("the path does not lead to a place inside the project")]
    NoPlaceInside,
    /// A name in it is no text, or has a sign that another system reads as something else.
    #[error("the path has a name that not every system can read")]
    UnreadableName,
    /// It is longer than 4,096 bytes.
    #[error("the path is longer than {LONGEST} bytes")]
    TooLong,
}

impl PathInProject {
    /// Takes the path of a file or folder of the project.
    ///
    /// # Errors
    ///
    /// Returns an error for the project folder itself, for a name that is no Unicode or has a
    /// `\` or a control sign in it, and for a very long path.
    pub fn new(path: &ProjectPath) -> Result<Self, PathInProjectError> {
        let mut text = String::new();
        for part in path.relative().components() {
            let Component::Normal(name) = part else {
                return Err(PathInProjectError::NoPlaceInside);
            };
            if !text.is_empty() {
                text.push('/');
            }
            text.push_str(name.to_str().ok_or(PathInProjectError::UnreadableName)?);
        }
        text.try_into()
    }

    /// Returns the path as text, for example to show it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Finds the place in the project of the one who reads this.
    ///
    /// # Errors
    ///
    /// Returns an error when a link leads out of the project, or the system cannot answer.
    pub fn resolve(&self, project: &ProjectRoot) -> Result<ProjectPath, PathError> {
        project.resolve(&self.0)
    }
}

impl TryFrom<String> for PathInProject {
    type Error = PathInProjectError;

    fn try_from(text: String) -> Result<Self, PathInProjectError> {
        if text.len() > LONGEST {
            return Err(PathInProjectError::TooLong);
        }
        if text.contains(|sign: char| sign == '\\' || sign.is_control()) {
            return Err(PathInProjectError::UnreadableName);
        }
        if text.split('/').any(|name| matches!(name, "" | "." | "..")) {
            return Err(PathInProjectError::NoPlaceInside);
        }
        Ok(Self(text))
    }
}

impl From<PathInProject> for String {
    fn from(path: PathInProject) -> Self {
        path.0
    }
}

impl fmt::Debug for PathInProject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PathInProject({:?})", self.0)
    }
}
