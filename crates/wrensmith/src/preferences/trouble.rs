// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What can be wrong with a settings file, in a form that can be compared and told.

use std::io;
use std::path::PathBuf;

use wrensmith_project::settings::{Problem, ProblemKind, SetError, Settings, ValueProblem};
use wrensmith_project::{BrokenReason, ChangeError, SaveError};

use super::values::Values;

/// Something in a file that does not count.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Found {
    pub(super) file: PathBuf,
    pub(super) trouble: Trouble,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Trouble {
    /// One value is wrong.
    Value(&'static str, ValueProblem),
    /// A project sets what only the person may decide.
    NotAllowed(&'static str),
    /// The setting is right, and we have no texts in that language.
    NoTexts(String),
    /// Nothing in the file counts because of a mistake in this line.
    Line(usize),
    /// Nothing in the file counts, and no line is to blame.
    Broken,
    /// A newer app made the file.
    Newer,
    Unreadable(io::ErrorKind),
}

impl Trouble {
    /// Whether nothing in the file counts.
    pub(super) fn is_whole_file(&self) -> bool {
        match self {
            Self::Value(..) | Self::NotAllowed(_) | Self::NoTexts(_) => false,
            Self::Line(_) | Self::Broken | Self::Newer | Self::Unreadable(_) => true,
        }
    }

    /// Returns a name for the log, which holds nothing of the file.
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Value(..) => "value",
            Self::NotAllowed(_) => "not allowed",
            Self::NoTexts(_) => "no texts",
            Self::Line(_) | Self::Broken => "broken",
            Self::Newer => "newer",
            Self::Unreadable(_) => "unreadable",
        }
    }
}

/// Separates what counts from what does not.
pub(super) fn sort(settings: &Settings) -> (Values, Vec<Found>) {
    let found = settings.problems().iter().map(|problem| Found {
        file: problem.file.clone(),
        trouble: trouble(problem),
    });
    (Values::of(settings), found.collect())
}

fn trouble(problem: &Problem) -> Trouble {
    match &problem.kind {
        ProblemKind::Value { setting, reason, .. } => Trouble::Value(setting, *reason),
        ProblemKind::NotAllowed { setting } => Trouble::NotAllowed(setting),
        ProblemKind::Broken(BrokenReason::Syntax { line, .. }) => Trouble::Line(*line),
        ProblemKind::Newer(_) => Trouble::Newer,
        ProblemKind::Unreadable(error) => Trouble::Unreadable(error.kind()),
        // The other reasons, and what a later version of the crate adds.
        _ => Trouble::Broken,
    }
}

/// Why a choice is not in the file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Failure {
    /// Another program changes the file, so a moment later it can work.
    Busy,
    ReadOnly,
    Newer,
    DiskFull,
    NotPermitted,
    /// The file itself needs a repair first.
    Broken,
    Other,
}

impl Failure {
    pub(super) fn of(error: &SetError) -> Self {
        let SetError::Change(error) = error else {
            return Self::Other;
        };
        match error {
            ChangeError::Busy(_) | ChangeError::Contested(_) => Self::Busy,
            ChangeError::Newer { .. } => Self::Newer,
            ChangeError::Broken { .. } | ChangeError::NotATable { .. } => Self::Broken,
            ChangeError::Unreadable { source, .. } | ChangeError::Keep { source, .. } => {
                Self::of_system(source)
            }
            ChangeError::Save(error) => match error {
                SaveError::ReadOnly(_) => Self::ReadOnly,
                SaveError::Folder { source, .. }
                | SaveError::Lookup { source, .. }
                | SaveError::Write { source, .. }
                | SaveError::Replace { source, .. } => Self::of_system(source),
                _ => Self::Other,
            },
            _ => Self::Other,
        }
    }

    fn of_system(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::DiskFull,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                Self::NotPermitted
            }
            _ => Self::Other,
        }
    }

    /// Returns a name for the log.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::ReadOnly => "read-only",
            Self::Newer => "newer",
            Self::DiskFull => "disk full",
            Self::NotPermitted => "not permitted",
            Self::Broken => "broken",
            Self::Other => "other",
        }
    }
}
