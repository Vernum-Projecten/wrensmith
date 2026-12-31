// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a screen reader gets.

#[cfg(not(target_os = "linux"))]
use gpui_kit::VisualTestContext;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Role, TestAppContext};

#[cfg(target_os = "macos")]
use std::path::Path;
#[cfg(target_os = "macos")]
use wrensmith_process::{Folder, Program, Start, Word};

#[cfg(not(target_os = "linux"))]
use super::support::press;
use super::support::{open, show};

#[cfg(not(target_os = "linux"))]
fn news(cx: &mut VisualTestContext) -> String {
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    let tree: serde_json::Value = serde_json::from_str(&tree.unwrap_or_default()).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    // The name of the element is only there in a debug build. The card of the start is a status too.
    let live = nodes
        .values()
        .find(|node| node["aria"]["role"] == "Status" && node["aria"]["label"] != "Test starts…");
    live.and_then(|node| node["aria"]["label"].as_str())
        .unwrap_or_default()
        .to_owned()
}

#[gpui_kit::test]
fn a_screen_reader_can_read_every_line(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| {
        show(folder, "one \x1b[31mred\x1b[0m\r\n\r\n日本 end")
    });
    terminal.has(cx, "end");
    assert_eq!(terminal.lines(cx), ["one red", "", "日本 end"]);
    let (role, label) = cx.update(|window, _| {
        let terminal = window.find("terminal");
        (terminal.role(), terminal.label().map(str::to_owned))
    });
    assert_eq!(role, Some(Role::Terminal));
    assert_eq!(label.as_deref(), Some("Test"));
}

/// On Linux, Orca finds the new lines itself, and gets no announcement while the terminal has the focus.
#[cfg(not(target_os = "linux"))]
#[gpui_kit::test]
fn a_screen_reader_says_new_lines_once(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| show(folder, "first\r\nsecond\r\n"));
    // They can come one after the other, and each is said once.
    let mut said: Vec<String> = Vec::new();
    terminal.until(cx, "the first lines", |cx| {
        let now = news(cx);
        if !now.is_empty() && said.last() != Some(&now) {
            said.push(now);
        }
        said.last().is_some_and(|last| last.ends_with("second"))
    });
    assert_eq!(said.join("\n"), "first\nsecond");
    cx.simulate_input("abc");
    press(cx, "enter");
    terminal.until(cx, "the answer", |cx| news(cx).contains("[abc"));
    assert!(!news(cx).contains("first"), "{}", news(cx));
}

/// A real shell shows each key itself, and brings a command back.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn a_command_of_a_shell_is_only_said_when_it_comes_back(cx: &mut TestAppContext) {
    let (terminal, cx) = open(cx, |folder| {
        let shell = Program::of_the_system(Path::new("/bin/bash"))?;
        Ok(Start::new(shell, Folder::elsewhere(folder)?)
            .argument(Word::fixed("--norc"))
            .argument(Word::fixed("--noprofile"))
            .argument(Word::fixed("-i"))
            .set("PS1", Word::fixed("ask> ")))
    });
    terminal.until(cx, "the prompt", |cx| news(cx).ends_with("ask>"));
    let mut said = Vec::new();
    let command = "expr 20 + 3";
    let mut shown = String::new();
    for sign in command.chars() {
        cx.simulate_input(&sign.to_string());
        shown.push(sign);
        // The pauses of a test pass faster than the shell writes, so this waits for each sign.
        terminal.until(cx, &shown, |cx| {
            said.push(news(cx));
            terminal.lines(cx).join("\n").contains(shown.trim_end())
        });
    }
    press(cx, "enter");
    terminal.until(cx, "the answer", |cx| {
        said.push(news(cx));
        news(cx).contains("23")
    });
    assert!(!said.iter().any(|said| said.contains("expr")), "{said:?}");
    press(cx, "up");
    terminal.until(cx, "the command", |cx| news(cx) == command);
}
