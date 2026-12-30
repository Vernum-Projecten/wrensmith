// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A second start that is not taken over says what to do.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, OperatingSystem, ScrollDelta, SharedString, TestAppContext, point, px};

use super::{advice, open, open_on, options};
use crate::process::AlreadyOpen;
use crate::theme::{self, InterfaceSize, Look, set_look};

#[gpui_kit::test]
fn enter_and_escape_close_the_window(cx: &mut TestAppContext) {
    cx.update(crate::start);
    for key in ["enter", "escape"] {
        cx.update(|cx| open(AlreadyOpen::NoAnswer, cx)).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("close-window").focused(), Some(true));
            window.press(key, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows(), [], "{key}");
    }
}

#[gpui_kit::test]
fn the_advice_names_the_program_of_each_system(cx: &mut TestAppContext) {
    cx.update(crate::start);
    for (system, program) in [
        (OperatingSystem::Mac, "Activity Monitor"),
        (OperatingSystem::Windows, "Task Manager"),
        (OperatingSystem::Linux, "system monitor"),
    ] {
        let text = SharedString::from(advice(AlreadyOpen::NoAnswer, system));
        assert!(text.contains(program), "{text}");
    }
    let text = SharedString::from(advice(AlreadyOpen::OtherVersion, OperatingSystem::Mac));
    assert!(text.contains("another version"), "{text}");
}

/// Windows draws no title bar for us, so our own takes a part of the window there.
#[gpui_kit::test]
fn the_button_and_some_text_are_there_in_the_smallest_window(cx: &mut TestAppContext) {
    cx.update(crate::start);
    for system in [
        OperatingSystem::Mac,
        OperatingSystem::Windows,
        OperatingSystem::Linux,
    ] {
        for percent in [75, 100, 200] {
            let look = Look {
                size: InterfaceSize::new(percent),
                ..Look::default()
            };
            let room = cx.update(|cx| {
                set_look(look, cx);
                open_on(system, AlreadyOpen::NoAnswer, cx).detach();
                options(system, cx).window_min_size.unwrap()
            });
            cx.run_until_parked();
            let window = cx.windows()[0];
            cx.simulate_window_resize(window, room);
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                let what = format!("{system:?} {percent}");
                let words = window.find("already-open").bounds();
                let line = theme::scaled(16., cx);
                assert!(words.size.height > line * 2., "{what}: {words:?}");
                let far = ScrollDelta::Pixels(point(px(0.), px(-10_000.)));
                window.scroll("already-open", far, cx);
                window.render_frame(cx);
                assert!(window.find("advice").visible(), "{what}");
                let button = window.find("close-window").bounds();
                assert!(button.bottom() <= room.height, "{what}: {button:?}");
                assert!(button.right() <= room.width && button.left() >= px(0.));
                assert!(button.top() >= words.bottom(), "{what}: {button:?}");
                window.remove_window();
            })
            .unwrap();
            cx.run_until_parked();
        }
    }
}
