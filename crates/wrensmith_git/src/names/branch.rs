// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

/// The name of a branch, such as `feature/night`.
#[derive(Clone, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct BranchName(Foreign<String>);

/// Why a text cannot be the name of a branch.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum NameProblem {
    /// There is no text.
    #[error("the name is empty")]
    Empty,
    /// This sign cannot stand in a name.
    #[error("{0:?} cannot stand in the name of a branch")]
    Sign(char),
    /// These two signs cannot stand beside each other: `..`, `//` or `@{{`.
    #[error("{0:?} cannot stand in the name of a branch")]
    Signs(&'static str),
    /// The name, or a part of it behind a slash, begins with a sign that is not allowed there.
    #[error("the name of a branch cannot begin with {0:?} there")]
    Start(char),
    /// The name ends with a slash or a point.
    #[error("the name of a branch cannot end with {0:?}")]
    End(char),
    /// A part of the name ends with `.lock`, which Git needs for itself.
    #[error("no part of the name of a branch can end with .lock")]
    Lock,
    /// Git uses this name for something else.
    #[error("Git needs this name for itself")]
    Reserved,
}

impl BranchName {
    /// Checks the name of a new branch, by the rules of `git check-ref-format --branch`.
    ///
    /// <https://git-scm.com/docs/git-check-ref-format>
    ///
    /// # Errors
    ///
    /// Returns the first [`NameProblem`].
    pub fn new(name: &str) -> Result<Self, NameProblem> {
        if name.is_empty() {
            return Err(NameProblem::Empty);
        }
        if name == "HEAD" || name == "@" {
            return Err(NameProblem::Reserved);
        }
        let wrong = |sign: &char| {
            sign.is_ascii_control()
                || matches!(sign, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        };
        if let Some(sign) = name.chars().find(wrong) {
            return Err(NameProblem::Sign(sign));
        }
        if let Some(first) = name
            .chars()
            .next()
            .filter(|first| matches!(first, '-' | '/'))
        {
            return Err(NameProblem::Start(first));
        }
        if let Some(last) = name.chars().last().filter(|last| matches!(last, '/' | '.')) {
            return Err(NameProblem::End(last));
        }
        for signs in ["..", "//", "@{"] {
            if name.contains(signs) {
                return Err(NameProblem::Signs(signs));
            }
        }
        for part in name.split('/') {
            if part.starts_with('.') {
                return Err(NameProblem::Start('.'));
            }
            if part.as_bytes().ends_with(b".lock") {
                return Err(NameProblem::Lock);
            }
        }
        Ok(Self(name.into()))
    }

    /// Takes a name that Git told. One that begins with `-` can be shown and nothing else.
    pub(crate) fn from_git(name: &str) -> Self {
        Self(name.into())
    }

    /// Returns it for the screen, and exactly with [`Foreign::raw`].
    #[must_use]
    pub const fn foreign(&self) -> &Foreign<String> {
        &self.0
    }
}

/// The name of a server that a repository knows, such as `origin`.
#[derive(Clone, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RemoteName(Foreign<String>);

impl RemoteName {
    pub(crate) fn from_git(name: &str) -> Self {
        Self(name.into())
    }

    /// Returns it for the screen, and exactly with [`Foreign::raw`].
    ///
    /// Git also takes an address in the place of a name. [`Remote`](crate::Remote) has a text that is
    /// safe to show for that.
    #[must_use]
    pub const fn foreign(&self) -> &Foreign<String> {
        &self.0
    }
}

macro_rules! shows_its_foreign_text {
    ($($name:ident)*) => {$(
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    )*};
}

shows_its_foreign_text!(BranchName RemoteName);

/// The number of a commit or of a file's content, in full.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CommitId(String);

impl CommitId {
    /// Reads a full number: 40 digits, or 64 in a repository with SHA-256.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let is_digit = |byte: u8| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f');
        (matches!(text.len(), 40 | 64) && text.bytes().all(is_digit)).then(|| Self(text.to_owned()))
    }

    /// Reads a number from a plan of Git, where it can be a short one.
    pub(crate) fn read_short(text: &str) -> Option<Self> {
        let is_digit = |byte: u8| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f');
        (matches!(text.len(), 4..=64) && text.bytes().all(is_digit)).then(|| Self(text.to_owned()))
    }

    /// Returns the whole number, for copying.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the first eight signs, for a list.
    #[must_use]
    pub fn short(&self) -> &str {
        self.0.get(..8).unwrap_or(&self.0)
    }

    /// Says whether it stands for nothing, as Git writes it with zeros.
    pub(crate) fn is_nothing(&self) -> bool {
        self.0.bytes().all(|digit| digit == b'0')
    }

    /// Returns it for a command.
    #[expect(
        clippy::expect_used,
        reason = "it has digits only, so it is not empty and begins with no `-`"
    )]
    pub(crate) fn word(&self) -> Word {
        Word::name(&Foreign::from(self.0.clone())).expect("digits are no option")
    }
}

impl fmt::Display for CommitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
