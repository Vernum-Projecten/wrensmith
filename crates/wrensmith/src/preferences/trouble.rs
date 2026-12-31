// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What can be wrong with a settings file, in a form that can be compared and told.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::settings::{
    Problem, ProblemKind, SetError, Settings, Shortcut, ValueMark, ValueProblem, ValueText,
};
use wrensmith_project::{BrokenReason, ChangeError, SaveError};

use super::values::{Name, Values};
use crate::menus;

/// Something in a file that does not count.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Found {
    pub(super) file: PathBuf,
    pub(super) trouble: Trouble,
    /// What stands there, for the screen and never for a log.
    pub(super) text: Option<ValueText>,
}

impl Found {
    /// Whether it is the value of this setting, and not the whole file.
    pub(super) fn is_about(&self, setting: Name) -> bool {
        match &self.trouble {
            Trouble::Value(name, ..) => *name == setting.in_file(),
            Trouble::NoTexts(_) => setting == Name::Language,
            Trouble::Keys(_) => setting == Name::Shortcuts,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Trouble {
    /// One value is wrong. The mark makes another wrong value another trouble.
    Value(&'static str, ValueProblem, ValueMark),
    /// The command with this permanent name has keys that do not count.
    Keys(String),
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
            Self::Value(..) | Self::Keys(_) | Self::NoTexts(_) => false,
            Self::Line(_) | Self::Broken | Self::Newer | Self::Unreadable(_) => true,
        }
    }

    /// Returns a name for the log, which holds nothing of the file.
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Value(..) => "value",
            Self::Keys(_) => "keys",
            Self::NoTexts(_) => "no texts",
            Self::Line(_) | Self::Broken => "broken",
            Self::Newer => "newer",
            Self::Unreadable(_) => "unreadable",
        }
    }
}

/// How far the file of the person could be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Reading {
    /// Its values count.
    Whole,
    /// It has a mistake, or a newer app made it.
    Unusable,
    /// The system did not let us read it, which can last a moment only.
    Refused,
}

impl Reading {
    pub(super) fn of(found: &[Found], file: &Path) -> Self {
        let own = found.iter().filter(|found| found.file == file);
        let mut whole = own.filter(|found| found.trouble.is_whole_file());
        match whole.next().map(|found| &found.trouble) {
            None => Self::Whole,
            Some(Trouble::Unreadable(_)) => Self::Refused,
            Some(_) => Self::Unusable,
        }
    }
}

/// What the files say, in the parts that the app needs.
pub(super) struct Sorted {
    pub(super) values: Values,
    /// What does not count.
    pub(super) found: Vec<Found>,
    /// How each shortcut stands in the file, by the name of its command. Never log it.
    pub(super) lines: BTreeMap<String, ValueText>,
}

/// Separates what counts from what does not.
pub(super) fn sort(settings: &Settings, file: &Path) -> Sorted {
    let values = Values::of(settings);
    let all = settings.problems().iter();
    // Those of the shortcuts come below, each with its command.
    let others = all.filter(|problem| !is_about_keys(&problem.kind));
    let mut found: Vec<_> = others
        .map(|problem| Found {
            file: problem.file.clone(),
            trouble: trouble(problem),
            text: settings.text(problem),
        })
        .collect();
    let keys = |command: &str, text| Found {
        file: file.to_owned(),
        trouble: Trouble::Keys(command.to_owned()),
        text,
    };
    let shortcuts = settings.shortcuts();
    let wrong = shortcuts.wrong().iter();
    found.extend(wrong.map(|wrong| keys(wrong.command.raw(), Some(wrong.text.clone()))));
    let do_not_exist = values.shortcuts.iter().filter(|(_, chosen)| {
        matches!(chosen, Shortcut::Keys(all) if all.iter().any(|one| menus::keys::read(one).is_none()))
    });
    let line = |command: &str| shortcuts.line(command).cloned();
    found.extend(do_not_exist.map(|(command, _)| keys(command, line(command))));
    let lines = shortcuts.iter().filter_map(|(command, _)| {
        let line = shortcuts.line(command)?;
        Some((command.to_owned(), line.clone()))
    });
    let lines = lines.collect();
    Sorted {
        values,
        found,
        lines,
    }
}

fn is_about_keys(kind: &ProblemKind) -> bool {
    matches!(
        kind,
        ProblemKind::Value {
            reason: ValueProblem::NotKeys,
            ..
        }
    )
}

fn trouble(problem: &Problem) -> Trouble {
    match &problem.kind {
        ProblemKind::Value {
            setting,
            reason,
            mark,
        } => Trouble::Value(setting, *reason, *mark),
        ProblemKind::Broken(BrokenReason::Syntax { line, .. }) => Trouble::Line(*line),
        ProblemKind::Newer(_) => Trouble::Newer,
        ProblemKind::Unreadable(error) => Trouble::Unreadable(error.kind()),
        // The other reasons, those of a project, and what a later version of the crate adds.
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
