// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person has to know about the other programs.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext, SharedString};
use wrensmith_process::{EnvironmentProblem, Leftover, Leftovers, Programs, StartError};
use wrensmith_project::Foreign;

use crate::language::Text;
use crate::messages::{self, Message, Offer, Topic, Words, words};
use crate::tasks;

/// Says that no program can start, so nothing can be checked or built.
pub(super) fn cannot_start(error: &StartError, cx: &mut App) {
    tracing::warn!(%error, "the app cannot start programs");
    let reason = match error {
        StartError::AppMoved => Text::new("programs.none.moved"),
        StartError::NotAsked => Text::new("programs.none.not_asked"),
        _ => Text::new("programs.none.system"),
    };
    show_that_nothing_starts(reason, cx);
}

/// Says the same when the system did not even tell where the app is.
pub(super) fn nothing_starts(cx: &mut App) {
    show_that_nothing_starts(Text::new("programs.none.system"), cx);
}

fn show_that_nothing_starts(reason: Text, cx: &mut App) {
    let message = Message {
        topic: Topic::NoPrograms,
        kind: NotificationType::Error,
        title: words(Text::new("programs.none.title")),
        lines: vec![words(reason)],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

/// Waits for the environment of the person, and says so when it is not complete.
pub(super) fn environment(programs: &Arc<Programs>, cx: &mut App) {
    let programs = Arc::clone(programs);
    let origin = {
        let programs = Arc::clone(&programs);
        cx.background_spawn(async move { programs.wait_for_environment() })
    };
    let task = cx.spawn(async move |cx| {
        let origin = origin.await;
        cx.update(|cx| match origin.problem {
            Some(problem) => {
                tracing::warn!(%problem, "the environment of the person is not complete");
                messages::show(incomplete(&problem, programs), cx);
            }
            None => messages::withdraw(Topic::Environment, cx),
        });
    });
    tasks::keep(task, cx);
}

fn incomplete(problem: &EnvironmentProblem, programs: Arc<Programs>) -> Message {
    let what = match problem {
        EnvironmentProblem::StartFilesLeftOut(_) => Text::new("programs.environment.start_files"),
        EnvironmentProblem::StillTheEarlierAnswer(_) => Text::new("programs.environment.earlier"),
        // On Windows it comes from the registry, and there is no shell to blame.
        _ if cfg!(windows) => Text::new("programs.environment.windows"),
        _ => Text::new("programs.environment.no_answer"),
    };
    let again = Offer {
        id: "look-again",
        name: Text::new("programs.environment.look_again"),
        act: Rc::new(move |cx| {
            messages::withdraw(Topic::Environment, cx);
            match programs.refresh() {
                Ok(()) => environment(&programs, cx),
                Err(error) => cannot_start(&error, cx),
            }
        }),
    };
    Message {
        topic: Topic::Environment,
        kind: NotificationType::Warning,
        title: words(Text::new("programs.environment.title")),
        lines: vec![
            words(what),
            words(Text::new("programs.environment.what_it_means")),
        ],
        offers: vec![again],
        on_close: None,
    }
}

/// Tells which programs of the last time still run. Nothing ends them until the person says so.
pub(super) fn leftovers(found: Leftovers, cx: &mut App) {
    if !found.unreadable.is_empty() {
        // They can come from a newer version, and nobody can do anything about them.
        let count = found.unreadable.len();
        tracing::warn!(count, "some lists of programs cannot be read");
    }
    if found.programs.is_empty() {
        return;
    }
    let count = u64::try_from(found.programs.len()).unwrap_or(u64::MAX);
    let title: Words = Rc::new(move || Text::new("programs.left.title").count(count, &[]));
    let names = names(&found.programs);
    let message = Message {
        topic: Topic::Leftovers,
        kind: NotificationType::Warning,
        title,
        lines: vec![
            Rc::new(move || names.clone()),
            words(Text::new("programs.left.what_to_do")),
        ],
        offers: vec![end(found.programs)],
        on_close: None,
    };
    messages::show(message, cx);
}

/// Returns the names once each, because one build has many compilers.
fn names(programs: &[Leftover]) -> SharedString {
    let mut names: Vec<String> = programs
        .iter()
        .map(|program| Foreign::<String>::from(program.name()).to_string())
        .collect();
    names.sort();
    names.dedup();
    names.join(", ").into()
}

fn end(programs: Vec<Leftover>) -> Offer {
    let programs = Cell::new(programs);
    Offer {
        id: "end-programs",
        name: Text::new("programs.left.end"),
        act: Rc::new(move |cx| {
            messages::withdraw(Topic::Leftovers, cx);
            let programs = programs.take();
            let ending = cx.background_spawn(async move { end_each(programs) });
            let task = cx.spawn(async move |cx| {
                if !ending.await {
                    cx.update(still_there);
                }
            });
            tasks::keep(task, cx);
        }),
    }
}

/// Ends the programs, and says whether all of them are gone.
#[cfg(unix)]
fn end_each(programs: Vec<Leftover>) -> bool {
    /// How long each one gets to end by itself.
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(3);
    let mut all = true;
    for program in programs {
        if let Err(error) = program.end(LIMIT) {
            tracing::warn!(%error, "a program of an earlier run is still running");
            all = false;
        }
    }
    all
}

/// Windows ends the programs with the app, so there never are any.
#[cfg(not(unix))]
fn end_each(_: Vec<Leftover>) -> bool {
    true
}

fn still_there(cx: &mut App) {
    let message = Message {
        topic: Topic::Leftovers,
        kind: NotificationType::Error,
        title: words(Text::new("programs.left.still_there")),
        lines: vec![words(Text::new("programs.left.end_yourself"))],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}
