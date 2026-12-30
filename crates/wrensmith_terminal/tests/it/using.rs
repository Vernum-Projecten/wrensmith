// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does with the text on the screen.

use gpui_kit::component::input::{Copy, SelectAll};
use gpui_kit::test::{ClickOptions, TestWindowExt as _};
use gpui_kit::{Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point};
use wrensmith_terminal::{Find, FindPrevious, OpenLink, SelectWithKeyboard};

use super::support::{answer, draw, numbered, open, press, show};

/// A place in the first line, in the middle of a sign near this column.
fn first_line(columns: f32) -> Point<Pixels> {
    point(Pixels::from(columns * 8.), Pixels::from(10.))
}

fn copied(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[gpui_kit::test]
fn a_double_click_selects_a_word_to_copy(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| show(folder, "one two\r\nthree\r\n"));
    terminal.has(cx, "three");
    cx.update(|window, cx| {
        let options = ClickOptions::new()
            .with_offset(first_line(2.))
            .with_count(2);
        window.click_with_options("terminal", options, cx);
    });
    cx.dispatch_action(Copy);
    terminal.until(cx, "the word", |cx| copied(cx).as_deref() == Some("one"));
    cx.dispatch_action(SelectAll);
    cx.dispatch_action(Copy);
    terminal.until(cx, "all text", |cx| {
        copied(cx).is_some_and(|text| text.trim_end() == "one two\nthree")
    });
}

#[gpui_kit::test]
fn the_keyboard_selects_and_copies(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| show(folder, "one\r\ntwo"));
    terminal.has(cx, "two");
    cx.dispatch_action(SelectWithKeyboard);
    let said = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.try_find("terminal-state").is_some())
    };
    terminal.until(cx, "the help", said);
    press(cx, "home shift-up shift-right enter");
    terminal.until(cx, "the text", |cx| copied(cx).as_deref() == Some("ne\nt"));
    // The program heard none of these keys.
    terminal.until(cx, "the end of selecting", |cx| !said(cx));
    assert_eq!(terminal.lines(cx), ["one", "two"]);
}

#[gpui_kit::test]
fn a_search_counts_and_goes_from_place_to_place(cx: &mut TestAppContext) {
    let text = numbered(300, "");
    let (terminal, cx) = open(cx, |folder| show(folder, text));
    terminal.has(cx, "line 299");
    cx.dispatch_action(Find);
    draw(cx);
    cx.simulate_input("line 29");
    let count = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.find("terminal-found").label().map(str::to_owned))
    };
    terminal.until(cx, "the last one", |cx| {
        count(cx).as_deref() == Some("11 of 11")
    });
    cx.dispatch_action(FindPrevious);
    terminal.until(cx, "the one before", |cx| {
        count(cx).as_deref() == Some("10 of 11")
    });
    // The first one is far above, so the screen moves there.
    cx.simulate_input("9 no");
    terminal.until(cx, "nothing", |cx| {
        count(cx).as_deref() == Some("Nothing found")
    });
    press(cx, "escape");
    terminal.until(cx, "no search", |cx| {
        cx.update(|window, _| window.try_find("terminal-found").is_none())
    });
    cx.simulate_input("typed");
    terminal.has(cx, "typed");
}

#[gpui_kit::test]
fn an_address_only_opens_after_a_question(cx: &mut TestAppContext) {
    let text = "\x1b]8;;https://user@evil.example/x\x07bank.example\x1b]8;;\x07\r\n";
    let (terminal, cx) = open(cx, |folder| show(folder, text));
    terminal.has(cx, "bank.example");
    // A click alone selects.
    cx.update(|window, cx| window.click_at("terminal", first_line(3.), cx));
    draw(cx);
    let asks =
        |cx: &mut VisualTestContext| cx.update(gpui_kit::component::WindowExt::has_active_dialog);
    assert!(!asks(cx));

    cx.update(|window, cx| {
        let secondary = Modifiers::secondary_key(cx);
        let options = ClickOptions::new()
            .with_offset(first_line(3.))
            .with_modifiers(secondary);
        window.click_with_options("terminal", options, cx);
    });
    terminal.until(cx, "the question", asks);
    let shown = cx.update(|window, _| window.find("terminal-preview").label().map(str::to_owned));
    assert_eq!(shown.as_deref(), Some("https://user@evil.example/x"));
    assert_eq!(cx.opened_url(), None);
    answer(cx, &["escape"]);
    terminal.until(cx, "no question", |cx| !asks(cx));
    assert_eq!(cx.opened_url(), None);

    // The keyboard reaches it too.
    cx.dispatch_action(OpenLink);
    terminal.until(cx, "the question", asks);
    answer(cx, &["enter"]);
    terminal.until(cx, "the browser", |cx| {
        cx.opened_url().as_deref() == Some("https://user@evil.example/x")
    });
}

/// The list has no room for a long address, and the end of it can be another host.
#[gpui_kit::test]
fn an_address_of_the_list_only_opens_after_a_question(cx: &mut TestAppContext) {
    let evil = "https://github.com-login-0123456789012345678901234567890123456789@evil.example/x";
    let (terminal, cx) = open(cx, |folder| {
        show(folder, format!("{evil}\r\nhttps://docs.example/\r\nready"))
    });
    terminal.has(cx, "ready");
    cx.dispatch_action(OpenLink);
    let asks =
        |cx: &mut VisualTestContext| cx.update(gpui_kit::component::WindowExt::has_active_dialog);
    terminal.until(cx, "the list", asks);
    draw(cx);
    let label = |cx: &mut VisualTestContext, number: usize| {
        let id = ("terminal-address", number);
        cx.update(|window, _| window.find(id).label().map(str::to_owned))
    };
    let number = usize::from(label(cx, 0).as_deref() != Some(evil));
    assert_eq!(label(cx, number).as_deref(), Some(evil));
    cx.update(|window, cx| window.click(("terminal-address", number), cx));
    let shown = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let preview = window.try_find("terminal-preview")?;
            preview.label().map(str::to_owned)
        })
    };
    terminal.until(cx, "the question", |cx| shown(cx).as_deref() == Some(evil));
    assert_eq!(cx.opened_url(), None);
    answer(cx, &["enter"]);
    terminal.until(cx, "the browser", |cx| {
        cx.opened_url().as_deref() == Some(evil)
    });
}

#[gpui_kit::test]
fn older_lines_come_back_with_the_keyboard_and_the_wheel(cx: &mut TestAppContext) {
    let text = numbered(500, ".");
    let (terminal, cx) = open(cx, |folder| show(folder, text));
    terminal.has(cx, "line 499.");
    press(cx, "shift-home");
    terminal.has(cx, "line 0.");
    press(cx, "shift-end");
    terminal.has(cx, "line 499.");
    cx.update(|window, cx| {
        let up = gpui_kit::ScrollDelta::Lines(point(0., 400.));
        window.scroll("terminal", up, cx);
    });
    terminal.has(cx, "line 100.");
    // Typing goes back to where the text goes.
    cx.simulate_input("a");
    terminal.has(cx, "line 499.");
}
