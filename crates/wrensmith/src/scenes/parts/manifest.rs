// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The features that a game gets in its `Cargo.toml` with a part.
//!
//! They stay when the part goes again. One too many breaks nothing, and a scene on the disk or the code of the game
//! can need it.

use std::rc::Rc;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, Entity, SharedString, Task};
use semver::Version;
use wrensmith_project::features::{self, ByHand, Features, Wanted};
use wrensmith_project::loader::{LoaderSource, TextChange, WriteProblem};

use crate::bevy_names::PartName;
use crate::language::Text;
use crate::messages::{self, Message, Topic};
use crate::project::Project;
use crate::scenes::report::Change;
use crate::{tasks, tools};

/// What the file of a game needs for a part.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Needs {
    /// It has everything.
    Nothing,
    Change(TextChange),
    /// The app does not write these lines.
    ByHand(Vec<ByHand>),
    /// The library of the game does not have the part. The newer one comes first.
    NewerLibrary {
        from: Version,
        to: Version,
    },
}

/// Looks what the file of the game needs for a part: features of Bevy, and those that read the part in the game.
pub(super) fn look(part: &PartName, project: &Entity<Project>, cx: &App) -> Task<Needs> {
    let wanted = part.wanted();
    if wanted.is_empty() {
        return Task::ready(Needs::Nothing);
    }
    let project = project.read(cx);
    let Some(game) = project.game().cloned() else {
        return Task::ready(unknown(&wanted));
    };
    let root = project.root().clone();
    let source = LoaderSource::of_this_version();
    let disk = tools::disk(cx);
    let work = move || {
        disk.begins();
        match features::propose(&root, &game, &wanted, &source) {
            Ok(Features::AreThere) => Needs::Nothing,
            Ok(Features::Change(change)) => Needs::Change(change),
            Ok(Features::ByHand(lines)) => Needs::ByHand(lines),
            Ok(Features::OlderLibrary { from, to }) => Needs::NewerLibrary { from, to },
            Err(error) => {
                tracing::warn!(%error, "nobody knows which features a game has");
                unknown(&wanted)
            }
        }
    };
    tasks::on_own_thread("the features of a game", work, cx)
}

/// Returns what a game may need whose file nobody could read.
fn unknown(wanted: &[Wanted]) -> Needs {
    let wanted = wanted.iter().filter(|one| !one.may_be_missing);
    let lines: Vec<ByHand> = wanted
        .map(|one| ByHand::Add {
            of: one.of,
            features: one.features.clone(),
        })
        .collect();
    if lines.is_empty() {
        Needs::Nothing
    } else {
        Needs::ByHand(lines)
    }
}

/// Writes the change that the person agreed to.
pub(super) fn write(
    change: TextChange,
    project: &Entity<Project>,
    _for: &Change,
    cx: &App,
) -> Task<Result<(), WriteProblem>> {
    let root = project.read(cx).root().clone();
    let disk = tools::disk(cx);
    let work = move || {
        disk.begins();
        change.write(&root).map_err(|error| error.reason)
    };
    tasks::on_own_thread("a change of Cargo.toml", work, cx)
}

pub(super) fn why(problem: &WriteProblem) -> SharedString {
    match problem {
        WriteProblem::Changed => Text::new("add_component.manifest.changed").into(),
        _ => Text::new("add_component.manifest.not_written").into(),
    }
}

/// Says that the file stayed as it was, and so did the scene.
pub(super) fn tell(problem: &WriteProblem, cx: &mut App) {
    tracing::warn!(%problem, "a game did not get a feature");
    let why = why(problem);
    let message = Message {
        topic: Topic::NotChanged,
        kind: NotificationType::Error,
        title: messages::words(Text::new("add_component.manifest.title")),
        lines: vec![Rc::new(move || why.clone())],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}
