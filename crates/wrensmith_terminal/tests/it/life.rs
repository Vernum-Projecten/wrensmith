// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the start of a program to its end.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use wrensmith_process::{Ended, Start, StartError, Word};
use wrensmith_terminal::{State, TerminalEvent};

use super::support::{Terminal, draw, draw_a_while, helper, open, press, show};

#[gpui_kit::test]
fn a_program_shows_its_text_and_hears_the_person(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| {
        show(folder, "h\u{e9}llo \x1b[1mworld\x1b[0m\r\n")
    });
    terminal.has(cx, "h\u{e9}llo world");
    assert!(matches!(terminal.state(cx), State::Running));
    assert!(terminal.has_event(TerminalEvent::Started));
    cx.simulate_input("typed \u{fc}");
    press(cx, "enter");
    terminal.has(cx, "[typed ");
}

#[gpui_kit::test]
fn the_end_of_a_program_is_said_and_it_can_start_again(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| {
        Ok(helper(folder, "code")?.argument(Word::number(3)))
    });
    let ended = TerminalEvent::Ended(Ended::Code(3));
    terminal.until(cx, "the end", |_| terminal.has_event(ended));
    // The last words stay.
    terminal.has(cx, "last words");
    let said = cx.update(|window, _| window.find("terminal-state").label().map(str::to_owned));
    assert_eq!(said.as_deref(), Some("Test ended with code 3"));

    terminal.events.lock().unwrap().clear();
    cx.update(|window, cx| window.click("terminal-start-again", cx));
    terminal.until(cx, "the second end", |_| terminal.has_event(ended));
}

#[gpui_kit::test]
fn a_program_that_is_not_there_is_named(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| {
        let program = wrensmith_process::Program::named("no-such-program");
        let folder = wrensmith_process::Folder::elsewhere(folder)?;
        Ok(wrensmith_process::Start::new(program, folder))
    });
    terminal.until(cx, "the error", |_| {
        terminal.has_event(TerminalEvent::CouldNotStart)
    });
    let State::CouldNotStart(error) = terminal.state(cx) else {
        panic!("{:?}", terminal.state(cx));
    };
    assert!(matches!(*error, StartError::Find(_)), "{error:?}");
    draw(cx);
    let label = |id: &'static str, cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, _| window.find(id).label().map(str::to_owned))
            .unwrap_or_default()
    };
    assert_eq!(label("terminal-state", cx), "Test could not start");
    assert!(label("terminal-reason", cx).starts_with("no-such-program is not installed"));
    assert_eq!(label("terminal-start-again", cx), "Try again");
}

/// This is how a person stops a program that does not listen.
#[gpui_kit::test]
fn a_program_that_never_stops_writing_can_be_stopped_at_once(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| helper(folder, "flood"));
    terminal.until(cx, "the program", |cx| {
        matches!(terminal.state(cx), State::Running)
    });
    cx.update(|window, cx| window.press("enter", cx));
    terminal.until_with(draw_a_while, cx, "a busy program", |_| {
        terminal.has_event(TerminalEvent::Busy)
    });
    assert!(cx.read_entity(&terminal.panel, |panel, _| panel.is_busy()));
    let begun = Instant::now();
    cx.update(|window, cx| window.press("ctrl-c", cx));
    terminal.until_with(draw_a_while, cx, "the end", |cx| {
        matches!(terminal.state(cx), State::Ended(_))
    });
    let took = begun.elapsed();
    assert!(took < Duration::from_secs(5), "it took {took:?}");
    assert!(!cx.read_entity(&terminal.panel, |panel, _| panel.is_busy()));
}

#[gpui_kit::test]
fn a_program_that_is_done_with_its_work_is_quiet(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| show(folder, "ready"));
    terminal.has(cx, "ready");
    // One word is no work.
    assert!(!terminal.has_event(TerminalEvent::Busy));
}

#[gpui_kit::test]
fn a_bell_calls_somebody_who_is_not_there(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, ring);
    terminal.has(cx, "ready");
    cx.update(gpui_kit::Window::blur);
    ring_now(&terminal, cx);
    draw(cx);
    assert!(is_called(&terminal, cx));

    cx.update(|window, cx| {
        let focus = gpui_kit::Focusable::focus_handle(terminal.panel.read(cx), cx);
        window.focus(&focus, cx);
    });
    draw(cx);
    assert!(!is_called(&terminal, cx));
}

#[gpui_kit::test]
fn a_bell_calls_somebody_who_is_in_another_app(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, ring);
    terminal.has(cx, "ready");
    cx.deactivate_window();
    ring_now(&terminal, cx);
    draw(cx);
    assert!(is_called(&terminal, cx));

    cx.update(|window, _| window.activate_window());
    draw(cx);
    assert!(!is_called(&terminal, cx));
}

#[gpui_kit::test]
fn a_bell_does_not_call_somebody_who_is_there(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, ring);
    terminal.has(cx, "ready");
    ring_now(&terminal, cx);
    draw(cx);
    assert!(!is_called(&terminal, cx));
}

/// Describes a program that rings its bell as soon as the test says so.
fn ring(folder: &Path) -> Result<Start, Box<dyn Error>> {
    Ok(helper(folder, "ring")?.argument(Word::path(&folder.join("ring"))?))
}

fn ring_now(terminal: &Terminal, cx: &mut gpui_kit::VisualTestContext) {
    fs::write(terminal.folder.path().join("ring"), "").unwrap();
    terminal.until(cx, "the bell", |_| terminal.has_event(TerminalEvent::Bell));
}

fn is_called(terminal: &Terminal, cx: &mut gpui_kit::VisualTestContext) -> bool {
    cx.read_entity(&terminal.panel, |panel, _| panel.wants_attention())
}

/// Text is only lost when nobody can keep it any more, and the person sees it.
#[cfg(unix)]
#[gpui_kit::test]
fn a_program_that_does_not_read_is_named(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| {
        let shell = wrensmith_process::Program::of_the_system(std::path::Path::new("/bin/sh"))?;
        let folder = wrensmith_process::Folder::elsewhere(folder)?;
        // The system throws away a long line that nobody reads, unless the program wants each key.
        let script = "stty raw -echo; echo ready; exec sleep 600";
        Ok(wrensmith_process::Start::new(shell, folder)
            .argument(Word::fixed("-c"))
            .argument(Word::fixed(script)))
    });
    terminal.has(cx, "ready");
    let text = "a".repeat(15 * 1024 * 1024);
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
    let said = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, _| {
            let note = window.try_find("terminal-state")?;
            note.label().map(str::to_owned)
        })
    };
    assert_eq!(said(cx), None);
    for _ in 0..4 {
        cx.dispatch_action(gpui_kit::component::input::Paste);
    }
    terminal.until(cx, "the note", |cx| {
        said(cx).is_some_and(|note| note.starts_with("The program does not read."))
    });
}

#[gpui_kit::test]
fn closing_the_terminal_ends_the_program(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| show(folder, "here"));
    terminal.has(cx, "here");
    let file = std::fs::File::open(terminal.folder.path().join("bytes")).unwrap();
    assert!(file.try_lock().is_err());
    // The list of all programs stays, as in an app that goes on.
    let _programs = std::sync::Arc::clone(&terminal.programs);
    let _folder = terminal.folder;
    drop(terminal.panel);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let begun = Instant::now();
    while file.try_lock().is_err() {
        assert!(begun.elapsed() < Duration::from_secs(60), "it still runs");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn a_program_learns_that_its_window_has_another_size(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| {
        let shell = wrensmith_process::Program::of_the_system(std::path::Path::new("/bin/sh"))?;
        let folder = wrensmith_process::Folder::elsewhere(folder)?;
        let script = "while :; do echo \"size $(stty size)\"; sleep 0.1; done";
        Ok(wrensmith_process::Start::new(shell, folder)
            .argument(Word::fixed("-c"))
            .argument(Word::fixed(script)))
    });
    let last = |cx: &mut gpui_kit::VisualTestContext| {
        let lines = terminal.lines(cx);
        lines
            .iter()
            .rfind(|line| line.starts_with("size "))
            .cloned()
    };
    terminal.until(cx, "a size", |cx| last(cx).is_some());
    let before = last(cx);
    let half = gpui_kit::size(gpui_kit::Pixels::from(500.), gpui_kit::Pixels::from(300.));
    cx.simulate_resize(half);
    terminal.until(cx, "another size", |cx| last(cx) != before);
}
