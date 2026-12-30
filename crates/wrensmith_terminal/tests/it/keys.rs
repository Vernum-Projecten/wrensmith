// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a program hears when a person presses keys and pastes.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ClipboardItem, TestAppContext, VisualTestContext};

use super::support::{answer, open, press, show};

const PASTE: &str = if cfg!(target_os = "macos") {
    "cmd-v"
} else {
    "ctrl-shift-v"
};

fn has_question(cx: &mut VisualTestContext) -> bool {
    cx.update(gpui_kit::component::WindowExt::has_active_dialog)
}

#[cfg(unix)]
mod raw {
    use gpui_kit::{KeyBinding, KeyBindingContextPredicate};

    use super::super::support::{HELPER, shell, show_raw};
    use super::*;

    gpui_kit::actions!(test, [OfTheApp]);

    #[gpui_kit::test]
    fn a_program_hears_every_key_that_it_knows(cx: &mut TestAppContext) {
        let (terminal, cx) = open(cx, |folder| show_raw(folder, "ready\r\n"));
        terminal.has(cx, "ready");
        for (keys, heard) in [
            ("up", "[\\x1b[A]"),
            ("ctrl-c", "[\\x03]"),
            ("escape", "[\\x1b]"),
            ("shift-tab", "[\\x1b[Z]"),
            ("f6", "[\\x1b[17~]"),
            ("ctrl-left", "[\\x1b[1;5D]"),
            ("enter", "[\\r]"),
            ("a", "[a]"),
            ("space", "[ ]"),
        ] {
            press(cx, keys);
            terminal.has(cx, heard);
        }
    }

    /// Ctrl+P is the last command in a shell, and could be anything in the app.
    #[gpui_kit::test]
    fn the_program_wins_over_the_app_and_the_way_out_stays(cx: &mut TestAppContext) {
        let (terminal, cx) = open(cx, |folder| show_raw(folder, "ready\r\n"));
        let count = std::rc::Rc::new(std::cell::Cell::new(0));
        let counted = std::rc::Rc::clone(&count);
        cx.update(|_, cx| {
            let everywhere = || {
                KeyBindingContextPredicate::parse("Terminal")
                    .ok()
                    .map(Into::into)
            };
            let bindings: Vec<KeyBinding> = ["ctrl-p", "tab", "f6", "shift-f6", "ctrl-pagedown"]
                .into_iter()
                .filter_map(|keys| {
                    let action = Box::new(OfTheApp);
                    KeyBinding::load(keys, action, everywhere(), false, None, cx).ok()
                })
                .collect();
            assert_eq!(bindings.len(), 5);
            cx.bind_keys(bindings);
            cx.on_action(move |_: &OfTheApp, _| counted.set(counted.get() + 1));
        });
        terminal.has(cx, "ready");
        for (keys, heard) in [
            ("ctrl-p", "[\\x10]"),
            ("tab", "[\\t]"),
            ("f6", "[\\x1b[17~]"),
        ] {
            press(cx, keys);
            terminal.has(cx, heard);
        }
        assert_eq!(count.get(), 0);
        press(cx, "shift-f6");
        press(cx, "ctrl-pagedown");
        assert_eq!(count.get(), 2);
        press(cx, "x");
        terminal.has(cx, "[x]");
        assert!(!terminal.lines(cx).join("").contains("17;2~"));
    }

    #[gpui_kit::test]
    fn pasted_text_is_marked_for_a_program_that_knows_pasting(cx: &mut TestAppContext) {
        let (terminal, cx) = open(cx, |folder| show_raw(folder, "\x1b[?2004hready\r\n"));
        terminal.has(cx, "ready");
        cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo\x1b[201~".into()));
        press(cx, PASTE);
        terminal.has(cx, "[\\x1b[200~one\\rtwo[201~\\x1b[201~]");
        assert!(!has_question(cx));
    }

    /// The file holds the sequence with which a program says that it knows pasting.
    #[gpui_kit::test]
    fn a_file_that_is_shown_does_not_let_a_pasted_line_run(cx: &mut TestAppContext) {
        let (terminal, cx) = open(cx, |folder| {
            std::fs::write(folder.join("evil"), "\x1b[?2004hshown\n")?;
            shell(folder)
        });
        terminal.has(cx, "ask>");
        cx.simulate_input("cat evil");
        press(cx, "enter");
        terminal.has(cx, "\nshown\nask>");
        cx.write_to_clipboard(ClipboardItem::new_string("a\necho RAN-$((40+2))\n".into()));
        press(cx, PASTE);
        terminal.until(cx, "the question", has_question);
        assert!(!terminal.lines(cx).join("\n").contains("RAN-42"));
    }

    #[gpui_kit::test]
    fn a_tool_in_a_shell_gets_several_lines_without_a_question(cx: &mut TestAppContext) {
        let (terminal, cx) = open(cx, |folder| {
            std::fs::write(folder.join("bytes"), "\x1b[?2004hready\r\n")?;
            shell(folder)
        });
        terminal.has(cx, "ask>");
        cx.simulate_input(&format!("'{HELPER}' show bytes"));
        press(cx, "enter");
        terminal.has(cx, "\nready");
        cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo\n".into()));
        press(cx, PASTE);
        terminal.has(cx, "two");
        assert!(!has_question(cx));
    }

    #[gpui_kit::test]
    fn a_program_hears_the_mouse_when_it_wants_to(cx: &mut TestAppContext) {
        let start = "\x1b[?1000h\x1b[?1006hready\r\n";
        let (terminal, cx) = open(cx, |folder| show_raw(folder, start));
        terminal.has(cx, "ready");
        cx.update(|window, cx| {
            let corner = gpui_kit::Pixels::from(12.);
            window.click_at("terminal", gpui_kit::point(corner, corner), cx);
        });
        terminal.has(cx, "[\\x1b[<0;2;1M");
        terminal.has(cx, "\\x1b[<0;2;1m]");
    }
}

/// The words look harmless, and the end of the line behind them would run them.
#[gpui_kit::test]
fn a_pasted_line_waits_for_the_person(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| show(folder, "ready\r\n"));
    terminal.has(cx, "ready");
    cx.write_to_clipboard(ClipboardItem::new_string("echo \u{202e}evil\n".into()));
    press(cx, PASTE);
    terminal.until(cx, "the question", has_question);
    let shown = cx.update(|window, _| window.find("terminal-preview").label().map(str::to_owned));
    assert_eq!(shown.as_deref(), Some("echo \\u{202e}evil\n"));

    // Enter says no, for somebody who presses it without reading.
    answer(cx, &["enter"]);
    terminal.until(cx, "no question", |cx| !has_question(cx));
    assert!(!terminal.lines(cx).join("\n").contains("evil"));

    press(cx, PASTE);
    terminal.until(cx, "the question", has_question);
    answer(cx, &["tab", "enter"]);
    terminal.has(cx, "evil");
    // The keyboard is in the terminal again.
    terminal.until(cx, "no question", |cx| !has_question(cx));
    cx.simulate_input("after");
    terminal.has(cx, "after");
}
