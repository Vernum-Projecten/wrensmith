// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What can be wrong with a settings file, in a form that can be compared and told.

use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::settings::{
    Level, Problem, ProblemKind, SetError, Settings, ValueMark, ValueProblem,
};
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
    /// One value is wrong. The mark makes another wrong value another trouble.
    Value(&'static str, ValueProblem, ValueMark),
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

/// How far the settings files could be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Reading {
    /// The values in it count.
    Whole,
    /// It has a mistake, or a newer app made it.
    Unusable,
    /// The system did not let us read it, which can last a moment only.
    Refused,
}

impl Reading {
    pub(super) fn of(found: &[Found], file: &Path) -> Self {
        Self::of_all(found.iter().filter(|found| found.file == file))
    }

    /// Returns how far several files together could be used.
    pub(super) fn of_all<'a>(found: impl IntoIterator<Item = &'a Found>) -> Self {
        let found = found.into_iter().map(|found| &found.trouble);
        let mut reading = Self::Whole;
        for trouble in found.filter(|trouble| trouble.is_whole_file()) {
            if matches!(trouble, Trouble::Unreadable(_)) {
                return Self::Refused;
            }
            reading = Self::Unusable;
        }
        reading
    }
}

/// Separates what counts from what does not.
pub(super) fn sort(settings: &Settings) -> (Values, Vec<Found>) {
    sort_where(settings, |_| true)
}

/// The same, with the problems of some levels only.
pub(super) fn sort_where(
    settings: &Settings,
    wanted: impl Fn(Level) -> bool,
) -> (Values, Vec<Found>) {
    let problems = settings.problems().iter();
    let problems = problems.filter(|problem| wanted(problem.level));
    let found = problems.map(|problem| Found {
        file: problem.file.clone(),
        trouble: trouble(problem),
    });
    (Values::of(settings), found.collect())
}

fn trouble(problem: &Problem) -> Trouble {
    match &problem.kind {
        ProblemKind::Value {
            setting,
            reason,
            mark,
        } => Trouble::Value(setting, *reason, *mark),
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
    /// A folder has the name of the file.
    IsAFolder,
    /// A file stands in the place of its folder.
    NoFolder,
    TooLarge,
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
            io::ErrorKind::IsADirectory => Self::IsAFolder,
            io::ErrorKind::NotADirectory => Self::NoFolder,
            io::ErrorKind::FileTooLarge => Self::TooLarge,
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
            Self::IsAFolder => "a folder",
            Self::NoFolder => "no folder",
            Self::TooLarge => "too large",
            Self::Other => "other",
        }
    }
}
