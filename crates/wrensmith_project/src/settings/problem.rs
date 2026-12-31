// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io;
use std::path::PathBuf;

use toml_edit::Item;

use super::Level;
use crate::document::BrokenReason;
use wrensmith_place::PathError;

/// Something in a settings file that does not count. The other settings still do.
#[derive(Debug, thiserror::Error)]
#[error("something in {} does not count", .file.display())]
#[non_exhaustive]
pub struct Problem {
    /// The file with the problem.
    pub file: PathBuf,
    /// The level of the file.
    pub level: Level,
    /// What is wrong.
    #[source]
    pub kind: ProblemKind,
}

/// What is wrong in a settings file.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ProblemKind {
    /// One value is wrong, so the next lower level counts.
    #[error("the value of `{setting}` does not count")]
    Value {
        /// The name of the setting, such as `interface.theme`.
        setting: &'static str,
        /// Why the value does not count.
        #[source]
        reason: ValueProblem,
        /// Differs for another wrong value.
        mark: ValueMark,
    },
    /// A project sets something that only the user may decide.
    #[error("`{setting}` can only stand in the editor settings")]
    NotAllowed {
        /// The name of the setting.
        setting: &'static str,
    },
    /// Nothing in the file can be used. The next change sets the user's own file aside.
    #[error("the file is broken")]
    Broken(#[source] BrokenReason),
    /// A newer Wrensmith wrote the file, so nothing in it is used or changed.
    #[error("the file has version {0}, which is newer than this Wrensmith")]
    Newer(i64),
    /// The file exists and cannot be read.
    #[error("the file cannot be read")]
    Unreadable(#[source] io::Error),
    /// The file is a link that leads out of the project, or cannot be looked up.
    #[error(transparent)]
    Path(PathError),
}

/// Tells two wrong values apart. It does not show the value, so it can be logged.
///
/// Compare marks of one run only.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct ValueMark(u64);

impl ValueMark {
    pub(super) fn of(item: &Item) -> Self {
        let mut item = item.clone();
        // A space or a comment beside the value makes no other value.
        if let Some(value) = item.as_value_mut() {
            value.decor_mut().clear();
        }
        let mut hasher = DefaultHasher::new();
        item.to_string().hash(&mut hasher);
        Self(hasher.finish())
    }
}

impl fmt::Debug for ValueMark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ValueMark")
    }
}

/// Why a value does not count. It never holds the value itself, so it can be logged.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ValueProblem {
    /// Another kind of value belongs here.
    #[error("it must be {0}")]
    WrongKind(Kind),
    /// The value is none of the names that exist.
    #[error("it must be one of: {}", .0.join(", "))]
    NotOneOf(&'static [&'static str]),
    /// The number is too small or too large.
    #[error("it must be from {lowest} to {highest}")]
    OutOfRange {
        /// The lowest number that counts.
        lowest: i64,
        /// The highest number that counts.
        highest: i64,
    },
    /// The text is not a language tag of BCP 47, such as `en` or `pt-BR`.
    #[error("it must be `system` or a language tag such as `en` or `pt-BR`")]
    NotALanguage,
    /// The text is not the full path of a file.
    #[error("it must be `system` or the full path of a program")]
    NotAFullPath,
    /// The value is neither keys nor a list of them.
    #[error("it must be keys such as `ctrl-shift-p`, a list of them, or an empty list for none")]
    NotKeys,
}

/// The kinds of values in a settings file.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Kind {
    /// `true` or `false`.
    #[error("true or false")]
    Switch,
    /// A number without a fraction.
    #[error("a whole number")]
    WholeNumber,
    /// A text between quotes.
    #[error("a text between quotes")]
    Text,
    /// A table with names, such as `[interface]`.
    #[error("a table")]
    Table,
}
