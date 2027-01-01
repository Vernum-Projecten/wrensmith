// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The list of work without a window.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{TestAppContext, VisualContext};

use super::*;

fn say(words: &'static str) -> Words {
    Rc::new(move || words.into())
}

fn now(step: &'static str) -> Now {
    Now {
        step: say(step),
        percent: None,
        can_stop: true,
    }
}

fn describe(title: &'static str) -> Begin {
    Begin {
        title: say(title),
        stopped_by_person: say("you stopped it"),
        stopped: say("stopped"),
        of: Some("herd".into()),
        told_in: None,
        stop: Rc::new(|_| {}),
    }
}

fn begin(title: &'static str, cx: &mut TestAppContext) -> Running {
    cx.update(|cx| Running::begin(describe(title), now("begins"), cx))
}

/// Drops it in an update, as a window does that closes.
fn let_go(running: Running, cx: &mut TestAppContext) {
    cx.update(|_| drop(running));
}

fn fail(running: Running, cx: &mut TestAppContext) {
    let end = End::Failed {
        title: say("failed"),
        why: say("Try again."),
        way: Way::to(Text::new("build.again"), Rc::new(|_| {})),
    };
    cx.update(|cx| running.end(end, cx));
}

fn says(cx: &mut TestAppContext) -> Says {
    cx.update(|cx| the(cx).read(cx).says())
}

/// Returns the titles of what runs, and of what ended.
fn titles(cx: &mut TestAppContext) -> (Vec<String>, Vec<String>) {
    cx.update(|cx| {
        let work = the(cx);
        let work = work.read(cx);
        let running = work.running();
        let running = running.map(|job| (job.read(cx).begin().title)().to_string());
        let finished = work.finished().map(|one| (one.title)().to_string());
        (running.collect(), finished.collect())
    })
}

#[gpui_kit::test]
fn work_goes_from_the_running_to_the_finished(cx: &mut TestAppContext) {
    assert_eq!(says(cx), Says::Nothing);
    let first = begin("first", cx);
    let second = begin("second", cx);
    assert_eq!(says(cx), Says::Running(2));
    assert_eq!(titles(cx).0, ["first", "second"]);
    cx.update(|cx| first.end(End::Done { title: say("done") }, cx));
    assert_eq!(titles(cx), (vec!["second".into()], vec!["done".into()]));
    let_go(second, cx);
    // Nobody said how it ended, as when a window closes.
    let ended = vec!["stopped".into(), "done".into()];
    assert_eq!(titles(cx), (Vec::new(), ended), "the newest is first");
    assert_eq!(says(cx), Says::Nothing);
}

#[gpui_kit::test]
fn a_failure_is_told_until_somebody_looks(cx: &mut TestAppContext) {
    let other = begin("other", cx);
    let running = begin("work", cx);
    fail(running, cx);
    assert_eq!(says(cx), Says::Running(1), "what runs goes first");
    let_go(other, cx);
    assert_eq!(says(cx), Says::Failed(1));
    cx.update(|cx| the(cx).update(cx, Work::seen));
    assert_eq!(says(cx), Says::Nothing);
    assert_eq!(titles(cx).1, ["stopped", "failed"], "it stays in the list");
}

#[gpui_kit::test]
fn clear_leaves_what_runs(cx: &mut TestAppContext) {
    let running = begin("work", cx);
    let failing = begin("failing", cx);
    fail(failing, cx);
    cx.update(|cx| the(cx).update(cx, Work::clear));
    assert_eq!(titles(cx), (vec!["work".into()], Vec::new()));
    let_go(running, cx);
    assert_eq!(says(cx), Says::Nothing, "the cleared failure is not told");
}

#[gpui_kit::test]
fn the_end_says_who_stopped_it_and_how_long_it_took(cx: &mut TestAppContext) {
    const LONG: Duration = Duration::from_mins(6);
    let running = begin("work", cx);
    cx.executor().advance_clock(LONG);
    cx.update(|cx| {
        running.stopping(cx);
        running.end(End::Stopped, cx);
    });
    assert_eq!(titles(cx).1, ["you stopped it"]);
    cx.update(|cx| {
        let work = the(cx);
        let took = work.read(cx).finished().next().map(|one| one.took);
        assert_eq!(took, Some(LONG));
    });
}

#[gpui_kit::test]
fn only_the_newest_are_kept(cx: &mut TestAppContext) {
    for _ in 0..MOST_FINISHED {
        let old = begin("old", cx);
        let_go(old, cx);
    }
    let last = begin("last", cx);
    cx.update(|cx| last.end(End::Done { title: say("last") }, cx));
    let (_, finished) = titles(cx);
    assert_eq!(finished.len(), MOST_FINISHED);
    assert_eq!(finished.first().map(String::as_str), Some("last"));
}

#[gpui_kit::test]
fn whoever_shows_the_list_hears_each_change(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    let work = cx.update(the);
    let _observes = cx.update(|cx| cx.observe(&work, move |_, _| counted.set(counted.get() + 1)));
    let running = begin("work", cx);
    let mut before = 0;
    let mut heard = |what: &str| {
        assert!(count.get() > before, "{what}");
        before = count.get();
    };
    heard("it began");
    cx.update(|cx| running.tell(now("step"), cx));
    heard("a step");
    cx.update(|cx| running.stopping(cx));
    heard("it stops");
    cx.update(|cx| {
        let job = the(cx).read(cx).running().next().unwrap();
        let job = job.read(cx);
        assert_eq!((job.now().step)(), "step");
        assert!(job.is_stopping());
    });
    let_go(running, cx);
    heard("it ended");
}

/// A check of the tools takes a moment on most days, and nobody wants to hear of each one.
#[gpui_kit::test]
fn what_is_done_at_once_leaves_no_trace(cx: &mut TestAppContext) {
    let unseen = |cx: &mut TestAppContext| {
        cx.update(|cx| Running::begin_unseen(describe("work"), now("begins"), cx))
    };
    let quick = unseen(cx);
    cx.update(|cx| quick.end(End::Done { title: say("done") }, cx));
    cx.executor().advance_clock(LATE * 2);
    cx.run_until_parked();
    assert_eq!(titles(cx), (Vec::new(), Vec::new()));

    let slow = unseen(cx);
    cx.executor().advance_clock(LATE * 2);
    cx.run_until_parked();
    assert_eq!(says(cx), Says::Running(1));
    let_go(slow, cx);
    assert_eq!(titles(cx).1, ["stopped"]);

    // A failure that nobody else tells comes into the list at once, and only one time.
    let failing = unseen(cx);
    cx.update(|cx| failing.list(cx));
    cx.executor().advance_clock(LATE * 2);
    cx.run_until_parked();
    assert_eq!(says(cx), Says::Running(1));
    fail(failing, cx);
    assert_eq!(titles(cx).1, ["failed", "stopped"]);
}

/// A build has a line that says what it waits for, so the check that it waits for has none.
#[gpui_kit::test]
fn work_that_other_work_stands_for_is_left_out(cx: &mut TestAppContext) {
    let first = begin("first", cx);
    cx.executor().advance_clock(LATE);
    let second = begin("second", cx);
    let numbers = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let work = the(cx);
            let running = work.read(cx).running();
            running.map(|job| job.read(cx).number()).collect::<Vec<_>>()
        })
    };
    assert_eq!(numbers(cx), [1, 2]);
    cx.update(|cx| first.cover(true, cx));
    assert_eq!(titles(cx).0, ["second"]);
    cx.update(|cx| first.cover(false, cx));
    assert_eq!(numbers(cx), [1, 2], "each keeps its number and its place");
    cx.update(|cx| first.cover(true, cx));
    let_go(first, cx);
    assert_eq!(titles(cx), (vec!["second".into()], Vec::new()));
    let_go(second, cx);
    let last = begin("last", cx);
    assert_eq!(numbers(cx), [3], "no number comes twice");
    let_go(last, cx);
}

#[gpui_kit::test]
fn a_window_that_says_it_by_itself_hears_no_news(cx: &mut TestAppContext) {
    let (here, other) = (
        cx.add_empty_window().window_handle(),
        cx.add_empty_window().window_handle(),
    );
    let told = Begin {
        told_in: Some(Rc::new(move |window, _| window == here)),
        ..describe("work")
    };
    let _running = cx.update(|cx| Running::begin(told, now("begins"), cx));
    cx.update(|cx| {
        let news = the(cx).read(cx).news().1.cloned().unwrap();
        assert_eq!(news.words_in(here, cx), None);
        assert!(
            news.words_in(other, cx)
                .is_some_and(|it| it.contains("work"))
        );
    });
}

/// The app can end in the seconds before late work comes into the list.
#[gpui_kit::test]
fn work_that_goes_on_while_the_app_ends_does_no_harm(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let app = cx.new_app();
    let running = app.update(|cx| Running::begin_unseen(describe("work"), now("begins"), cx));
    app.update(|_| drop(running));
    app.quit();
    drop(app);
    executor.advance_clock(LATE * 2);
    executor.run_until_parked();
}
