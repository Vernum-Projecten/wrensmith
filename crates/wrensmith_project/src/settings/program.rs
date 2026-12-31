// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use toml_edit::Item;

use super::{Kind, ValueProblem};

const SYSTEM: &str = "system";

/// Where a program is that the app starts, such as Git.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProgramPlace {
    /// The one that the system finds, in the `PATH` of the user.
    System,
    /// This file and no other one, also when it is not there.
    At(FullPath),
}

impl ProgramPlace {
    /// Returns the text in the settings file.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::System => SYSTEM,
            Self::At(path) => &path.0,
        }
    }
}

/// The full path of a file, which can be written as text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FullPath(String);

impl FullPath {
    /// Takes a path, or returns nothing when it is not a full one or no text can hold it.
    #[must_use]
    pub fn new(path: &Path) -> Option<Self> {
        let text = path.to_str()?;
        (path.is_absolute() && !text.contains('\0')).then(|| Self(text.to_owned()))
    }

    /// Returns the path.
    #[must_use]
    pub fn to_path(&self) -> PathBuf {
        PathBuf::from(&self.0)
    }
}

pub(super) fn read(item: &Item) -> Result<ProgramPlace, ValueProblem> {
    match item.as_str().ok_or(ValueProblem::WrongKind(Kind::Text))? {
        SYSTEM => Ok(ProgramPlace::System),
        path => FullPath::new(Path::new(path))
            .map(ProgramPlace::At)
            .ok_or(ValueProblem::NotAFullPath),
    }
}
