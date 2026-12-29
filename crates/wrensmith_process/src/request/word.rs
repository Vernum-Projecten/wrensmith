// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};

/// Says why a request cannot be made.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequestError {
    /// A path has to say where it starts, so that it does not depend on the current folder.
    #[error("{} is not a full path", .0.display())]
    NotAbsolute(PathBuf),
    /// The folder does not lie inside the project.
    #[error("{} is not inside the project {}", folder.display(), project.display())]
    OutsideProject {
        /// The folder that was asked for.
        folder: PathBuf,
        /// The project it should lie in.
        project: PathBuf,
    },
}

/// Holds something that the user chose, in the app or in their own settings.
///
/// Making one is a claim. Never make one from a file of a project.
#[derive(Clone, PartialEq, Eq)]
pub struct UserChoice<T>(T);

impl<T> UserChoice<T> {
    /// Marks a value as chosen by the user.
    pub fn made_by_the_user(value: T) -> Self {
        Self(value)
    }

    pub(super) fn into_value(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for UserChoice<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UserChoice(..)")
    }
}

/// Is one argument of a program, or one value in its environment.
///
/// It comes from our own source code, from the user, or it names a file. There is no way to
/// make one from other text, so what a project says cannot end up here.
#[derive(Clone, PartialEq, Eq)]
pub struct Word(OsString);

impl Word {
    /// Takes a text that stands in our own source code.
    #[must_use]
    pub fn fixed(text: &'static str) -> Self {
        Self(text.into())
    }

    /// Takes the full path of a file or folder.
    ///
    /// A full path never looks like an option, so the name of a file in a project cannot
    /// change what the program does.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError::NotAbsolute`] for a path such as `scene.blend` or `--help`.
    pub fn path(path: &Path) -> Result<Self, RequestError> {
        if path.is_absolute() {
            Ok(Self(path.into()))
        } else {
            Err(RequestError::NotAbsolute(path.into()))
        }
    }

    /// Takes a number, such as a port or a size.
    #[must_use]
    pub fn number(number: u64) -> Self {
        Self(number.to_string().into())
    }

    /// Takes a text that the user chose.
    pub fn chosen(choice: UserChoice<impl Into<OsString>>) -> Self {
        Self(choice.into_value().into())
    }

    /// Puts a fixed text in front of a word, as in `--port=` and `8080`.
    #[must_use]
    pub fn joined(front: &'static str, word: &Self) -> Self {
        let mut text = OsString::from(front);
        text.push(&word.0);
        Self(text)
    }

    pub(super) fn of_trusted_project(text: String) -> Self {
        Self(text.into())
    }

    pub(crate) fn as_os_str(&self) -> &OsStr {
        &self.0
    }
}

impl fmt::Debug for Word {
    // An argument or a value can hold a key, so it never reaches a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Word(..)")
    }
}
