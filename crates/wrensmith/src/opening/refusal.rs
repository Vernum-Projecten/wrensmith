// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Why a folder does not open, and what a person can do about it.

use std::io;
use std::path::{Path, PathBuf};

use gpui_kit::{App, SharedString};
use wrensmith_project::look::{
    BevyInUse, BevyVersion, FileProblem, FileProblemKind, NoGame, Support,
};
use wrensmith_project::{Foreign, bevy};

use crate::language::Text;
use crate::projects::{self, words};

/// Why there is no window for a folder.
#[derive(Clone, Debug)]
pub(super) enum Refusal {
    /// The folder is gone, and its disk is there.
    Gone,
    DiskMissing,
    NotAFolder,
    NoAccess,
    NoCargoProject,
    /// Its `Cargo.toml`, or that of a package in it, cannot be used.
    Broken(FileProblem),
    /// The system did not let the app read that file, which can be so for a moment only.
    NotRead(FileProblem),
    /// It belongs to a workspace higher up.
    PartOf(Foreign<PathBuf>),
    NoGame(NoGame),
    /// The time for the look was over. Nothing has to be wrong with the project.
    TookTooLong,
    /// There is more in the folder than the app looks at, and what it saw has no game.
    TooMuch,
    /// It uses a line of Bevy that this app does not work with.
    OtherBevy(Box<BevyInUse>),
    /// The app has no folder for the answers of the person.
    NoHome,
    /// The app does not know where the settings of the person are, because it can start nothing.
    NoPrograms,
    /// The system has no dialog to choose a folder.
    NoDialog,
    NoWindow,
}

/// What the button that is not Cancel does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Way {
    /// Opens this folder in place of the one that was asked for.
    Open(PathBuf),
    /// Asks the system for another folder.
    Choose,
    LookAgain,
    /// Shows how a game goes to a newer Bevy.
    HowToMove,
}

impl Refusal {
    pub(super) const fn of_a_manifest(problem: FileProblem) -> Self {
        match problem.kind {
            FileProblemKind::Unreadable(_) => Self::NotRead(problem),
            _ => Self::Broken(problem),
        }
    }

    pub(super) fn title(&self, name: &str) -> SharedString {
        let named = |text: Text| text.with(&[("name", name)]);
        match self {
            Self::Gone | Self::DiskMissing | Self::NotAFolder | Self::NoAccess => {
                named(Text::new("opening.title.missing"))
            }
            Self::NoCargoProject | Self::NoGame(_) => named(Text::new("opening.title.no_game")),
            Self::Broken(problem) if is_of_the_project(problem) => {
                named(Text::new("opening.title.broken"))
            }
            Self::Broken(_) => named(Text::new("opening.title.broken_part")),
            Self::NotRead(_) => named(Text::new("opening.title.not_read")),
            Self::PartOf(_) => named(Text::new("opening.title.part_of")),
            Self::TookTooLong => named(Text::new("opening.title.too_long")),
            Self::TooMuch => named(Text::new("opening.title.too_much")),
            Self::OtherBevy(_) => named(Text::new("opening.title.other_bevy")),
            Self::NoHome | Self::NoPrograms | Self::NoWindow | Self::NoDialog => {
                Text::new("opening.title.cannot").into()
            }
        }
    }

    pub(super) fn text(&self, cx: &App) -> SharedString {
        match self {
            Self::Gone => Text::new("opening.gone").into(),
            Self::DiskMissing => Text::new("opening.disk_missing").into(),
            Self::NotAFolder => Text::new("opening.not_a_folder").into(),
            Self::NoAccess => Text::new("opening.no_access").into(),
            Self::NoCargoProject => Text::new("opening.no_cargo_project").into(),
            Self::Broken(problem) => {
                let reason = if is_of_the_project(problem) {
                    file_problem(&problem.kind)
                } else {
                    file_with_problem(problem)
                };
                Text::new("opening.broken").with(&[("reason", &reason)])
            }
            Self::NotRead(problem) => {
                Text::new("opening.not_read").with(&[("problem", &file_with_problem(problem))])
            }
            Self::PartOf(workspace) => Text::new("opening.part_of")
                .with(&[("folder", &projects::folder_words(workspace.raw(), cx))]),
            Self::NoGame(NoGame::WithoutBevy) => Text::new("opening.without_bevy").into(),
            Self::NoGame(NoGame::WithoutProgram) => Text::new("opening.without_program").into(),
            Self::TookTooLong => Text::new("opening.too_long").into(),
            Self::TooMuch => Text::new("opening.too_much").into(),
            Self::OtherBevy(used) => other_bevy(used),
            Self::NoHome => Text::new("opening.no_home").into(),
            Self::NoPrograms => Text::new("build.not_started.no_programs").into(),
            Self::NoDialog => Text::new("opening.no_dialog").into(),
            Self::NoWindow => Text::new("opening.no_window").into(),
        }
    }

    pub(super) fn way(&self) -> Option<(Text, Way)> {
        match self {
            Self::PartOf(workspace) => Some((
                Text::new("opening.open_workspace"),
                Way::Open(workspace.raw().clone()),
            )),
            Self::OtherBevy(used) if used.support == Support::TooOld => {
                Some((Text::new("opening.how_to_move"), Way::HowToMove))
            }
            Self::OtherBevy(_) | Self::NoHome | Self::NoPrograms | Self::NoDialog => None,
            Self::Broken(_)
            | Self::NotRead(_)
            | Self::NoAccess
            | Self::DiskMissing
            | Self::NoWindow
            | Self::TookTooLong => Some((Text::new("opening.look_again"), Way::LookAgain)),
            Self::Gone
            | Self::NotAFolder
            | Self::NoCargoProject
            | Self::NoGame(_)
            | Self::TooMuch => Some((Text::new("opening.choose_another"), Way::Choose)),
        }
    }

    /// Whether the folder can leave the list of projects, because no project is there.
    pub(super) fn can_be_forgotten(&self) -> bool {
        matches!(
            self,
            Self::Gone | Self::DiskMissing | Self::NotAFolder | Self::NoCargoProject
        )
    }
}

/// Whether the title names the file already.
fn is_of_the_project(problem: &FileProblem) -> bool {
    problem.file.raw() == Path::new("Cargo.toml")
}

fn other_bevy(used: &BevyInUse) -> SharedString {
    let text = match used.support {
        Support::TooNew => Text::new("opening.bevy_too_new"),
        _ => Text::new("opening.bevy_too_old"),
    };
    let ours = format!("{}.{}", bevy::SUPPORTED.major, bevy::SUPPORTED.minor);
    let theirs = match &used.version {
        BevyVersion::Exact(version) => version.to_string(),
        // This is how Cargo writes a plain number that a person gave.
        BevyVersion::Wanted(wanted) => wanted.to_string().trim_start_matches('^').to_owned(),
        BevyVersion::Unknown => SharedString::from(Text::new("opening.unknown_version")).into(),
    };
    let theirs = Foreign::from(theirs).to_string();
    text.with(&[("theirs", &theirs), ("ours", &ours)])
}

/// Says what is wrong with a file, as a part of a sentence of its own.
pub(super) fn file_problem(kind: &FileProblemKind) -> SharedString {
    match kind {
        FileProblemKind::Missing => Text::new("file_problem.missing").into(),
        FileProblemKind::Outside => Text::new("file_problem.outside").into(),
        FileProblemKind::NotAFile => Text::new("file_problem.not_a_file").into(),
        FileProblemKind::TooLarge => Text::new("file_problem.too_large").into(),
        FileProblemKind::NotReached => Text::new("file_problem.not_reached").into(),
        FileProblemKind::NotText => Text::new("file_problem.not_text").into(),
        FileProblemKind::Syntax { line, message } => Text::new("file_problem.syntax").with(&[
            ("line", &line.to_string()),
            ("message", &message.to_string()),
        ]),
        FileProblemKind::Unreadable(io::ErrorKind::ResourceBusy) => {
            Text::new("file_problem.in_use").into()
        }
        FileProblemKind::Unreadable(reason) => {
            Text::new("file_problem.unreadable").with(&[("reason", &reason.to_string())])
        }
        _ => Text::new("file_problem.unusable").into(),
    }
}

/// Writes a file with what is wrong with it.
pub(super) fn file_with_problem(problem: &FileProblem) -> SharedString {
    let file = words::folder(problem.file.raw(), None);
    format!("{file}: {}", file_problem(&problem.kind)).into()
}
