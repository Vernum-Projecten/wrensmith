// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};

use wrensmith_project::{Foreign, ProjectPath, readable};

/// Says why a request cannot be made.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequestError {
    /// A path has to say where it starts, so that it does not depend on the current folder.
    #[error("{} is not a full path", .0.display())]
    NotAbsolute(PathBuf),
    /// A name of a project is empty, or begins as an option does, so the program could take it for one.
    #[error("a name of the project looks like an option")]
    LooksLikeAnOption,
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

    pub(crate) fn into_value(self) -> T {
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
/// It comes from our own source code, from the user, or it names a file. Text from a project
/// does not fit by accident, and [`Word::in_project`] is the one way for a file of a project.
///
/// A name from a project that is no file, such as the branch of a repository, has [`Word::name`] and
/// [`Word::behind`]. Neither can be taken for an option.
///
/// The compiler cannot see everything. [`Word::path`] and [`Word::chosen`] believe the caller,
/// and a text that is stored for as long as the app runs passes as a fixed one. Whoever reviews
/// a change looks at those calls.
#[derive(Clone, PartialEq, Eq)]
pub struct Word(OsString);

impl Word {
    /// Takes a text that stands in our own source code.
    #[must_use]
    pub fn fixed(text: &'static str) -> Self {
        Self(text.into())
    }

    /// Takes the full path of a file or folder that the app or the user chose.
    ///
    /// A full path never looks like an option. For a file of a project, or one that a file of a
    /// project names, use [`Word::in_project`]: a path to another computer is a full one too.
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

    /// Takes the full path of a file or folder in a project, also when a file of the project
    /// names it.
    ///
    /// [`ProjectRoot::resolve`](wrensmith_project::ProjectRoot::resolve) made sure that it
    /// does not leave the project, also not through a link.
    #[must_use]
    pub fn in_project(path: &ProjectPath) -> Self {
        Self(readable(path.absolute()).into_owned().into())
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

    /// Takes a name from a project, such as a branch or a remote of Git.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError::LooksLikeAnOption`] when the name is empty or begins with `-`.
    pub fn name(name: &Foreign<impl AsRef<OsStr>>) -> Result<Self, RequestError> {
        let name = name.raw().as_ref();
        if name.is_empty() || name.as_encoded_bytes().starts_with(b"-") {
            Err(RequestError::LooksLikeAnOption)
        } else {
            Ok(Self(name.into()))
        }
    }

    /// Puts a fixed text in front of any name from a project, as in `refs/heads/` and `-x`.
    ///
    /// The text in front says what the name is, so the program takes it for nothing else. It has to be
    /// more than the start of an option: `--branch=` is fine, and `-` or an empty text is not.
    #[must_use]
    pub fn behind(front: &'static str, name: &Foreign<impl AsRef<OsStr>>) -> Self {
        debug_assert!(
            !front.trim_start_matches('-').is_empty(),
            "the name would stand at the start"
        );
        let mut text = OsString::from(front);
        text.push(name.raw());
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
