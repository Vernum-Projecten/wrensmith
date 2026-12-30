// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use super::word::{RequestError, UserChoice};

/// Says which program to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program(Which);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    /// A name to look for in the `PATH` of the user.
    Named(String),
    /// One file, wherever it is.
    At(PathBuf),
    /// A program that is installed together with the app.
    BesideTheApp(&'static str),
    /// The shell in which the user types commands.
    Shell,
}

impl Program {
    /// Names a program that is looked for in the user's `PATH`, such as `cargo`.
    #[must_use]
    pub fn named(name: &'static str) -> Self {
        Self(Which::Named(name.into()))
    }

    /// Names a program of our own that lies beside the app, such as the engine.
    ///
    /// The name has no `.exe`.
    #[must_use]
    pub fn beside_the_app(name: &'static str) -> Self {
        Self(Which::BesideTheApp(name))
    }

    /// Names a program that the system keeps at a fixed place, such as `/usr/bin/xcrun`.
    ///
    /// The path stands in our own code or starts with a folder that the system names. It never
    /// comes from a project.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError::NotAbsolute`] when the path is not a full one.
    pub fn of_the_system(path: &Path) -> Result<Self, RequestError> {
        if path.is_absolute() {
            Ok(Self(Which::At(path.into())))
        } else {
            Err(RequestError::NotAbsolute(path.into()))
        }
    }

    /// Takes the program that the user chose: a full path, or a name to look for.
    #[must_use]
    pub fn chosen(choice: UserChoice<String>) -> Self {
        let text = choice.into_value();
        let path = PathBuf::from(&text);
        Self(if path.is_absolute() {
            Which::At(path)
        } else {
            Which::Named(text)
        })
    }

    /// Names the shell in which the user types commands.
    ///
    /// On macOS and Linux that is the login shell. Windows has no such choice, so there it is the
    /// newest `PowerShell` that is installed.
    #[must_use]
    pub fn shell_of_the_user() -> Self {
        Self(Which::Shell)
    }

    /// Says whether this is Git or one of its parts, such as `git-lfs`.
    pub(crate) fn is_git(&self) -> bool {
        match &self.0 {
            Which::Named(name) => is_git(Path::new(name)),
            Which::At(path) => is_git(path),
            Which::BesideTheApp(_) | Which::Shell => false,
        }
    }

    pub(super) fn of_trusted_project(which: Which) -> Self {
        Self(which)
    }

    pub(crate) fn which(&self) -> &Which {
        &self.0
    }
}

/// Says whether the name of a file is one of Git. Windows and macOS see no difference between small
/// and large letters.
pub(crate) fn is_git(file: &Path) -> bool {
    let name = file.file_name().map_or_default(|name| {
        let name = name.to_string_lossy().to_ascii_lowercase();
        name.trim_end_matches([' ', '.']).to_owned()
    });
    let name = name.split('.').next().unwrap_or_default();
    name == "git" || name.starts_with("git-")
}
