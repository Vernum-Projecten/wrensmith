// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person has to know about the other programs.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext, SharedString, Task};
use wrensmith_process::{EnvironmentProblem, Leftover, Leftovers, Programs, StartError};
use wrensmith_project::Foreign;

use crate::language::Text;
use crate::messages::{self, Message, Offer, Topic, Words, words};
use crate::{computer, tasks};

/// Most shells answer sooner. After this the person hears what the app waits for.
const LATE: Duration = Duration::from_secs(3);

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
        // The shell can take many seconds, and GPUI has few threads for everything else.
        tasks::on_own_thread("environment", move || programs.wait_for_environment(), cx)
    };
    let late = tell_when_late(cx);
    let task = cx.spawn(async move |cx| {
        let origin = origin.await;
        drop(late);
        cx.update(|cx| {
            let is_complete = origin.is_complete();
            computer::the(cx).update(cx, |computer, cx| computer.know_all(is_complete, cx));
            match origin.problem {
                Some(problem) => {
                    tracing::warn!(%problem, "the environment of the person is not complete");
                    messages::show(incomplete(&problem, programs), cx);
                }
                None => messages::withdraw(Topic::Environment, cx),
            }
        });
    });
    tasks::keep(task, cx);
}

/// Says what the app waits for, unless the task ends before that.
fn tell_when_late(cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(LATE).await;
        cx.update(|cx| messages::show(still_waiting(), cx));
    })
}

fn still_waiting() -> Message {
    let what = if cfg!(windows) {
        Text::new("programs.environment.waits_for_windows")
    } else {
        Text::new("programs.environment.waits_for_the_shell")
    };
    Message {
        topic: Topic::Environment,
        kind: NotificationType::Info,
        title: words(Text::new("programs.environment.waiting")),
        lines: vec![words(what)],
        offers: Vec::new(),
        on_close: None,
    }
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
    let names = once_each(found.programs.iter().map(Leftover::name));
    let count = u64::try_from(found.programs.len()).unwrap_or(u64::MAX);
    messages::show(still_running(count, names, end(found.programs)), cx);
}

fn still_running(count: u64, names: SharedString, end: Offer) -> Message {
    let title: Words = Rc::new(move || Text::new("programs.left.title").count(count, &[]));
    Message {
        topic: Topic::Leftovers,
        kind: NotificationType::Warning,
        title,
        lines: vec![
            Rc::new(move || names.clone()),
            words(Text::new("programs.left.what_to_do")),
        ],
        offers: vec![end],
        on_close: None,
    }
}

/// Returns the names once each, because one build has many compilers.
fn once_each<'a>(names: impl Iterator<Item = &'a str>) -> SharedString {
    let mut names: Vec<String> = names
        .map(|name| Foreign::<String>::from(name).to_string())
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::TestAppContext;

    use super::{LATE, end, once_each, still_running, tell_when_late};
    use crate::MainWindow;
    use crate::messages::tests::{click, open_topics, words_of};
    use crate::messages::{self, Topic};

    #[gpui_kit::test]
    fn a_shell_that_takes_long_is_told_and_a_quick_one_is_not(cx: &mut TestAppContext) {
        cx.update(crate::start);
        let quick = cx.update(|cx| tell_when_late(cx));
        cx.executor().advance_clock(LATE / 2);
        drop(quick);
        cx.executor().advance_clock(LATE);
        cx.run_until_parked();
        assert_eq!(open_topics(cx), []);
        let slow = cx.update(|cx| tell_when_late(cx));
        cx.executor().advance_clock(LATE + Duration::from_millis(1));
        cx.run_until_parked();
        assert_eq!(open_topics(cx), [Topic::Environment]);
        drop(slow);
    }

    /// Nothing ends a program of the last time before the person says so.
    #[gpui_kit::test]
    fn programs_that_were_left_are_named_once_and_can_be_ended(cx: &mut TestAppContext) {
        cx.update(crate::start);
        cx.update(|cx| cx.set_reduce_motion(true));
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        cx.update(|cx| {
            let names = once_each(["rustc", "cargo", "rustc", "a\u{202e}b"].into_iter());
            messages::show(still_running(4, names, end(Vec::new())), cx);
        });
        let said = words_of(window, cx);
        assert_eq!(said[0], "4 programs of the last time still run");
        assert!(said[1].contains("cargo, rustc"), "{said:?}");
        assert!(!said[1].contains('\u{202e}'), "{said:?}");
        click("end-programs", window, cx);
        assert_eq!(open_topics(cx), []);
    }
}
