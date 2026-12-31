// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a screen reader says, from the keys and the bytes of a program to the tree of the window.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::test::TestInput;
use gpui_kit::{Entity, Keystroke, TestAppContext, VisualTestContext};
use wrensmith_process::{
    Environment, Folder, Program, Programs, Setup, Start, TerminalSize, UserChoice,
};

use crate::look;
use crate::paint::Cells;
use crate::panel::{Run, State, TerminalPanel, TypedText};
use crate::running::Session;
use crate::screen::Screen;

/// A terminal whose program is this test.
struct Talk {
    panel: Entity<TerminalPanel>,
    screen: Screen,
    cx: &'static mut VisualTestContext,
    last: Option<(String, String)>,
}

const SIZE: TerminalSize = TerminalSize {
    columns: 30,
    lines: 6,
    width: 240,
    height: 96,
};

impl Talk {
    fn new(cx: &mut TestAppContext) -> Self {
        let own = tempfile::tempdir().unwrap();
        let app = std::env::current_exe().unwrap();
        let setup = Setup::new(Environment::default(), app, own.path().join("records"));
        let programs = Arc::new(Programs::open(setup).unwrap());
        let folder = Folder::elsewhere(own.path()).unwrap();
        let run = Run::new(programs, "Test", move || {
            let program = Program::chosen(UserChoice::made_by_the_user("none".to_owned()));
            Start::new(program, folder.clone())
        });
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(cx);
        });
        let window = cx.add_window(|window, cx| {
            let mut panel = TerminalPanel::new(run, window, cx);
            panel.session = Some(Session::without_a_program().0);
            panel.state = State::Running;
            panel
        });
        let panel = window.root(cx).unwrap();
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        cx.simulate_accessibility_activation();
        Self {
            panel,
            screen: Screen::new(SIZE, look::for_tests()),
            cx,
            last: None,
        }
    }

    /// Lets the program write, without a pause after it.
    fn writes(&mut self, bytes: &str) -> &mut Self {
        self.screen.feed(bytes.as_bytes());
        let frame = Arc::new(self.screen.frame());
        self.panel
            .update(self.cx, |panel, cx| panel.show(frame, cx));
        self
    }

    /// Presses the keys of a text, without what the program does with them.
    fn types(&mut self, text: &str) -> &mut Self {
        let panel = self.panel.clone();
        self.cx.update(|window, cx| {
            let cells: Cells = panel.read(cx).cells.clone().unwrap();
            let typed = TypedText::new(panel.downgrade(), cells);
            let mut input = TestInput::new(typed, window);
            for sign in text.chars() {
                input.commit_text(&sign.to_string(), cx);
            }
        });
        self
    }

    fn presses(&mut self, key: &'static str) -> &mut Self {
        let key = Keystroke::parse(key).unwrap();
        self.panel.update(self.cx, |panel, cx| {
            assert!(panel.take_key(&key, false, cx));
        });
        self
    }

    fn pastes(&mut self, text: &str) -> &mut Self {
        self.panel
            .update(self.cx, |panel, cx| panel.paste(Some(text.to_owned()), cx));
        self
    }

    /// Types a text that the program shows, sign for sign.
    fn types_shown(&mut self, text: &str) -> &mut Self {
        for sign in text.chars() {
            let sign = sign.to_string();
            self.types(&sign).writes(&sign);
        }
        self
    }

    /// Waits until the program paused, and returns what was said.
    fn says(&mut self) -> String {
        self.cx.executor().advance_clock(Duration::from_millis(450));
        self.cx.run_until_parked();
        let now = self.region();
        if now == self.last {
            return String::new();
        }
        self.last.clone_from(&now);
        now.map_or_default(|(_, text)| text)
    }

    /// Returns the name and the text of what a screen reader hears of when one of them changes.
    fn region(&mut self) -> Option<(String, String)> {
        let tree = self.cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        let tree: serde_json::Value = serde_json::from_str(&tree.unwrap_or_default()).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find_map(|node| {
                let id = node["element_id"].as_str()?;
                let text = node["aria"]["label"].as_str()?;
                id.contains("terminal-news")
                    .then(|| (id.to_owned(), text.to_owned()))
            })
    }
}

/// Long after the last key. Today's clock is real, so this really waits.
fn much_later() {
    std::thread::sleep(Duration::from_millis(1_100));
}

#[gpui_kit::test]
fn an_answer_is_said_however_long_after_enter(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.types_shown("sudo").presses("enter").writes("\r\n");
    assert_eq!(talk.says(), "");
    // The first line of the answer stands where the cursor waited.
    assert_eq!(talk.writes("Password: ").says(), "Password:");
    much_later();
    assert_eq!(talk.writes("\r\ndone\r\n$ ").says(), "done\n$");
}

#[gpui_kit::test]
fn an_answer_is_said_with_a_full_history(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes(&"old\r\n".repeat(11_000)).writes("$ ").says();
    talk.types_shown("ls");
    assert_eq!(talk.says(), "");
    talk.presses("enter").writes("\r\nfile\r\n$ ");
    assert_eq!(talk.says(), "file\n$");
    talk.types_shown("ls")
        .presses("enter")
        .writes("\r\nfile\r\n$ ");
    assert_eq!(talk.says(), "file\n$");
}

#[gpui_kit::test]
fn an_answer_is_said_in_the_other_screen(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.writes("\x1b[?1049h\x1b[Hone\r\ntwo\r\nthree\r\nfour\r\nfive\r\n> ")
        .says();
    talk.types_shown("ls")
        .presses("enter")
        .writes("\r\nfile\r\n> ");
    assert_eq!(talk.says(), "file\n>");
    // The first screen comes back as it was, and only the answer to that is new.
    assert_eq!(talk.writes("\x1b[?1049lbye").says(), "bye");
}

#[gpui_kit::test]
fn the_same_answer_twice_is_said_twice(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    for _ in 0..8 {
        talk.types_shown("test")
            .presses("enter")
            .writes("\r\nok\r\n$ ");
        assert_eq!(talk.says(), "ok\n$");
    }
    // So is the same question.
    talk.types_shown("su")
        .presses("enter")
        .writes("\r\nPassword: ")
        .says();
    for _ in 0..8 {
        talk.presses("enter").writes("\r\nPassword: ");
        assert_eq!(talk.says(), "Password:");
    }
}

#[gpui_kit::test]
fn typed_text_is_not_said_slowly_or_fast(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    for sign in ["l", "s", " ", "-", "l"] {
        talk.types_shown(sign);
        assert_eq!(talk.says(), "", "{sign:?}");
        much_later();
    }
    // The program shows a key long after it was pressed, as over a slow network.
    talk.types("a");
    much_later();
    assert_eq!(talk.writes("a").says(), "");
    // It is faster than the program.
    talk.types("bcd").writes("b");
    assert_eq!(talk.says(), "");
    assert_eq!(talk.writes("cd").says(), "");
}

#[gpui_kit::test]
fn typed_text_is_not_said_over_the_end_of_a_line(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.types_shown("a command that is much longer");
    assert_eq!(talk.says(), "");
    talk.types_shown(" than one line of this terminal");
    assert_eq!(talk.says(), "");
    talk.presses("enter").writes("\r\nfile\r\n$ ");
    assert_eq!(talk.says(), "file\n$");
}

#[gpui_kit::test]
fn typed_text_is_not_said_with_two_commands(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.types_shown("ls")
        .presses("enter")
        .writes("\r\nfile\r\n$ ");
    talk.types_shown("pwd")
        .presses("enter")
        .writes("\r\n/home\r\n$ ");
    assert_eq!(talk.says(), "file\n$\n/home\n$");
    // The second one is typed while the first one runs, and the shell shows it again.
    talk.types_shown("sleep").presses("enter").writes("\r\n");
    talk.types_shown("pwd").presses("enter").writes("\r\n");
    assert_eq!(talk.says(), "");
    assert_eq!(talk.writes("$ pwd\r\n/home\r\n$ ").says(), "$\n/home\n$");
}

#[gpui_kit::test]
fn a_command_that_comes_back_is_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.presses("up").writes("git stash pop");
    assert_eq!(talk.says(), "git stash pop");
    talk.presses("up").writes("\x1b[4D\x1b[K");
    assert_eq!(talk.says(), "$ git stash");
    talk.presses("up").writes("\r$ git status\x1b[K");
    assert_eq!(talk.says(), "$ git status");
    // What the person takes away is not said.
    talk.presses("backspace").writes("\x08\x1b[K");
    assert_eq!(talk.says(), "");
}

#[gpui_kit::test]
fn what_tab_completes_is_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.types_shown("cd s").says();
    assert_eq!(talk.presses("tab").writes("rc/").says(), "rc/");
    // Also when nothing pauses between the keys.
    talk.types_shown("ma").presses("tab").writes("in.rs");
    assert_eq!(talk.says(), "in.rs");
}

#[gpui_kit::test]
fn a_second_question_in_the_line_is_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("Remove? [y/n] ").says();
    talk.types("y").writes("y Really? [y/n] ");
    assert_eq!(talk.says(), "Really? [y/n]");
    // This program does not show the key, and answers with a word that begins with it.
    talk.types("y").writes("yes, gone");
    assert_eq!(talk.says(), "yes, gone");
}

#[gpui_kit::test]
fn pasted_text_is_not_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.pastes("echo hello").writes("echo hello");
    assert_eq!(talk.says(), "");
    talk.presses("enter").writes("\r\nhello\r\n$ ");
    assert_eq!(talk.says(), "hello\n$");
}

#[gpui_kit::test]
fn a_password_is_not_said_and_not_kept(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("Password: ").says();
    talk.types("hunter2");
    assert_eq!(talk.says(), "");
    // Some programs show a star for each sign, also in a line of its own.
    assert_eq!(talk.writes("\r\n*******").says(), "");
    let is_kept = |talk: &mut Talk| {
        let reader = |panel: &TerminalPanel, _: &gpui_kit::App| panel.reader.remembers_typed_text();
        talk.panel.read_with(talk.cx, reader)
    };
    // It is wiped with the answer after it, or soon after the last key.
    assert!(is_kept(&mut talk));
    assert_eq!(talk.writes("\x1b[1;11H*******").says(), "");
    talk.presses("enter").writes("\r\n\nwelcome\r\n$ ");
    assert_eq!(talk.says(), "welcome\n$");
    assert!(!is_kept(&mut talk));
    talk.types("hunter2");
    talk.cx.executor().advance_clock(Duration::from_secs(6));
    talk.cx.run_until_parked();
    assert!(!is_kept(&mut talk));
}

#[gpui_kit::test]
fn a_shell_that_suggests_says_it_once_it_is_taken(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.types("g").writes("git status\x1b[9D");
    assert_eq!(talk.says(), "");
    talk.types("i").writes("i");
    assert_eq!(talk.says(), "");
    assert_eq!(talk.presses("right").writes("\x1b[8C").says(), "t status");
}

#[gpui_kit::test]
fn a_tool_that_draws_all_again_says_only_what_is_new(cx: &mut TestAppContext) {
    let draw = |answer: &str, typed: &str| {
        format!(
            "\x1b[2J\x1b[H{answer}+------+\r\n| >{typed:<4}|\r\n+------+\x1b[2;{}H",
            4 + typed.len()
        )
    };
    let mut talk = Talk::new(cx);
    talk.writes(&draw("", "")).says();
    talk.types("a").writes(&draw("", "a"));
    assert_eq!(talk.says(), "");
    talk.types("b").writes(&draw("", "ab"));
    assert_eq!(talk.says(), "");
    talk.presses("enter").writes(&draw("hello\r\n", ""));
    assert_eq!(talk.says(), "hello");
    assert_eq!(talk.writes(&draw("hello\r\n", "")).says(), "");
}

#[gpui_kit::test]
fn another_size_says_nothing_again(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("a line that takes more than one of the screen\r\n2\r\n3\r\n4\r\n5\r\n6\r\n$ ")
        .says();
    for (columns, lines) in [(30, 9), (60, 9), (12, 4), (30, 6)] {
        talk.screen.resize(TerminalSize {
            columns,
            lines,
            ..SIZE
        });
        assert_eq!(talk.writes("").says(), "", "{columns} and {lines}");
    }
}
