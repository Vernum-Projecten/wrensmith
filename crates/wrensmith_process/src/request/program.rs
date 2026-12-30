// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use super::word::UserChoice;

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

    pub(super) fn of_trusted_project(which: Which) -> Self {
        Self(which)
    }

    pub(crate) fn which(&self) -> &Which {
        &self.0
    }
}
