// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does with the text on the screen.

use std::time::Duration;

use gpui_kit::component::input::{Copy, SelectAll};
use gpui_kit::test::{ClickOptions, TestEventExt as _, TestWindowExt as _};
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

/// Rests the pointer on a button, and returns how wide its tip is.
fn tip(id: &'static str, cx: &mut VisualTestContext) -> f32 {
    let mut boxes = |at: Option<Point<Pixels>>| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let place = at.unwrap_or_else(|| window.find(id).bounds().center());
            window.pointer_move(place, None, cx);
        });
        cx.executor().advance_clock(Duration::from_secs(2));
        draw(cx);
        cx.update(|window, _| window.painted_quads())
    };
    let far = Pixels::from(1.);
    let before = boxes(Some(point(far, far)));
    let after = boxes(None).into_iter();
    // The button itself can get another colour, and a tip is wider than any of these.
    let new = after.filter(|it| before.iter().all(|old| old.bounds != it.bounds));
    new.map(|it| it.bounds.size.width.as_f32())
        .fold(0., f32::max)
}

/// The words of a tip are in no tree, so its width tells the reason from the name.
#[gpui_kit::test]
fn an_arrow_without_a_place_to_go_says_why(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| show(folder, "one two\r\n"));
    terminal.has(cx, "one two");
    cx.dispatch_action(Find);
    draw(cx);
    let arrows = ["terminal-find-previous", "terminal-find-next"];
    let is_off = |cx: &mut VisualTestContext| {
        cx.update(|window, _| arrows.map(|id| window.find(id).disabled() == Some(true)))
    };
    assert_eq!(is_off(cx), [true, true]);
    let reasons = arrows.map(|id| tip(id, cx));
    cx.simulate_input("two");
    terminal.until(cx, "one place", |cx| {
        cx.update(|window, _| window.find("terminal-found").label() == Some("1 of 1"))
    });
    assert_eq!(is_off(cx), [false, false]);
    let names = arrows.map(|id| tip(id, cx));
    for (reason, name) in reasons.into_iter().zip(names) {
        assert!(name > 20., "a tip with the name came: {name}");
        assert!(reason > name * 1.5, "{reason} says more than {name}");
    }
}

/// macOS and Windows show their own menu, which can go past the window.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn the_menu_stays_in_the_window_at_every_corner(cx: &mut TestAppContext) {
    use gpui_kit::test::TestQueryExt as _;
    use gpui_kit::{MouseButton, Role};

    let (terminal, cx) = open(cx, |folder| show(folder, "one two\r\n"));
    terminal.has(cx, "one two");
    let (room, panel) = cx.update(|window, cx| {
        window.render_frame(cx);
        (window.viewport_size(), window.find("terminal").bounds())
    });
    let edge = Pixels::from(4.);
    for at in [
        panel.origin + point(edge, edge),
        panel.top_right() + point(-edge, edge),
        panel.bottom_left() + point(edge, -edge),
        panel.bottom_right() - point(edge, edge),
    ] {
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        draw(cx);
        let menus: Vec<_> = cx.update(|window, _| {
            let menus = window.find_all_by_role(Role::Menu).into_iter();
            menus.map(|menu| menu.bounds()).collect()
        });
        let [menu] = menus.as_slice() else {
            panic!("at {at:?}: {menus:?}");
        };
        let nothing = Pixels::ZERO;
        assert!(menu.left() >= nothing && menu.top() >= nothing, "{menu:?}");
        assert!(
            menu.right() <= room.width && menu.bottom() <= room.height,
            "at {at:?}: {menu:?} in {room:?}"
        );
        press(cx, "escape");
        draw(cx);
        let is_open = cx.update(|window, _| !window.find_all_by_role(Role::Menu).is_empty());
        assert!(!is_open, "at {at:?}");
    }
}
