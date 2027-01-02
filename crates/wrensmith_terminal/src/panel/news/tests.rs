// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a screen reader says, from the keys and the bytes of a program to the tree of the window.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::Root;
use gpui_kit::test::TestInput;
use gpui_kit::{AppContext as _, Entity, Keystroke, TestAppContext, VisualTestContext};
use wrensmith_process::{
    Environment, Folder, Program, Programs, Setup, Start, TerminalSize, UserChoice,
};

use crate::look;
use crate::paint::Cells;
use crate::panel::{Run, State, TerminalPanel, TypedText};
use crate::running::{Command, Happening, Session};
use crate::screen::Screen;

/// A terminal whose program is this test.
struct Talk {
    panel: Entity<TerminalPanel>,
    screen: Screen,
    cx: &'static mut VisualTestContext,
    last: Option<(String, String)>,
    /// The app can write here as long as the test runs.
    _own: tempfile::TempDir,
}

const SIZE: TerminalSize = TerminalSize {
    columns: 30,
    lines: 6,
    width: 240,
    height: 96,
};

impl Talk {
    fn new(cx: &mut TestAppContext) -> Self {
        let talk = Self::without_a_listener(cx);
        talk.cx.simulate_accessibility_activation();
        talk
    }

    fn without_a_listener(cx: &mut TestAppContext) -> Self {
        let own = tempfile::tempdir().unwrap();
        let app = std::env::current_exe().unwrap();
        let mut setup = Setup::new(Environment::default(), app, own.path().join("records"));
        // No program runs here, and the shell that is asked would outlive the test.
        setup.asks_the_system = false;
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
        let mut made = None;
        let window = cx.add_window(|window, cx| {
            let panel = cx.new(|cx| {
                let mut panel = TerminalPanel::new(run, window, cx);
                panel.session = Some(Session::without_a_program().0);
                panel.state = State::Running;
                panel
            });
            made = Some(panel.clone());
            Root::new(panel, window, cx)
        });
        let panel = made.unwrap();
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        Self {
            panel,
            screen: Screen::new(SIZE, look::for_tests()),
            cx,
            last: None,
            _own: own,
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

    fn later(&mut self, seconds: u64) {
        self.cx
            .executor()
            .advance_clock(Duration::from_secs(seconds));
        self.cx.run_until_parked();
    }

    /// Returns typed text that the terminal remembers and the program did not show.
    fn hidden(&mut self) -> String {
        self.panel
            .read_with(self.cx, |panel, _| panel.reader.hidden())
    }

    /// Lets the terminal hear something from its thread.
    fn hears(&mut self, happening: Happening) {
        let panel = self.panel.clone();
        self.cx.update(|window, cx| {
            panel.update(cx, |panel, cx| panel.hear(happening, window, cx));
        });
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
                // The name of the element is only there in a debug build. No other status is on the screen here.
                let id = node["accesskit_id"].as_str()?;
                let text = node["aria"]["label"].as_str()?;
                (node["aria"]["role"] == "Status").then(|| (id.to_owned(), text.to_owned()))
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
    assert_eq!(talk.writes("\x1b[1;11H*******").says(), "");
    talk.presses("enter").writes("\r\n\nwelcome\r\n$ ");
    // It is wiped with the answer after it, or soon after the last key.
    assert_eq!(talk.says(), "welcome\n$");
    assert_eq!(talk.hidden(), "");
    talk.types("hunter2");
    assert_eq!(talk.hidden(), "hunter2");
    talk.later(6);
    assert_eq!(talk.hidden(), "");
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
    for (columns, lines) in [(30, 9), (60, 9), (12, 4), (30, 6), (17, 6)] {
        talk.screen.resize(TerminalSize {
            columns,
            lines,
            ..SIZE
        });
        assert_eq!(talk.writes("").says(), "", "{columns} and {lines}");
    }
}

#[gpui_kit::test]
fn a_hidden_text_is_wiped_by_its_own_age(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("PIN (14 s): ").says();
    talk.types("1234").writes("\rPIN (13 s): ");
    assert_eq!(talk.says(), "PIN (13 s):");
    assert_eq!(talk.hidden(), "1234");
    // A later key does not keep it.
    talk.later(3);
    talk.types("5").later(3);
    assert_eq!(talk.hidden(), "5");
    talk.later(3);
    assert_eq!(talk.hidden(), "");
}

#[gpui_kit::test]
fn a_program_that_shows_only_the_last_sign_is_silent(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("Token: ").says();
    for (sign, shown) in [
        ("h", "h"),
        ("u", "\x08*u"),
        ("n", "\x08*n"),
        ("t", "\x08*t"),
    ] {
        talk.types(sign).writes(shown);
        assert_eq!(talk.says(), "", "{sign}");
    }
    let draw = |stars: usize| {
        let stars = "*".repeat(stars);
        format!(
            "\x1b[2J\x1b[HToken\r\n| {stars:<8} |\r\n+---+\x1b[2;{}H",
            3 + stars.len()
        )
    };
    talk.writes(&draw(0)).says();
    for stars in 1..4 {
        talk.types("x").writes(&draw(stars));
        assert_eq!(talk.says(), "", "{stars}");
    }
}

#[gpui_kit::test]
fn echo_that_goes_off_and_on_is_followed(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("name: ").says();
    talk.types_shown("ann").types("hidden").types_shown("bob");
    assert_eq!((talk.says(), talk.hidden()), (String::new(), String::new()));
    talk.presses("enter").writes("\r\npassword: ");
    talk.types("secret").presses("enter").writes("\r\nname: ");
    talk.types_shown("eve")
        .presses("enter")
        .writes("\r\nhello\r\n");
    assert_eq!(talk.says(), "password:\nname:\nhello");
    assert_eq!(talk.hidden(), "");
}

#[gpui_kit::test]
fn two_terminals_do_not_mix_their_text(cx: &mut TestAppContext) {
    let mut one = Talk::new(cx);
    let mut two = Talk::new(cx);
    one.writes("Password: ").says();
    two.writes("$ ").says();
    one.types("hunter2");
    two.types_shown("ls")
        .presses("enter")
        .writes("\r\nhunter2\r\n$ ");
    assert_eq!(two.says(), "hunter2\n$");
    assert_eq!(
        (one.says().as_str(), one.hidden().as_str()),
        ("", "hunter2")
    );
    assert_eq!(two.hidden(), "");
    one.presses("enter").writes("\r\nwelcome\r\n");
    assert_eq!(
        (one.says().as_str(), one.hidden().as_str()),
        ("welcome", "")
    );
}

#[gpui_kit::test]
fn a_typed_word_in_an_answer_is_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("Name?\r\n").says();
    talk.types_shown("ruben").presses("enter").writes("\r\n");
    assert_eq!(talk.says(), "");
    talk.later(20);
    assert_eq!(talk.writes("Hello ruben\r\n").says(), "Hello ruben");
    talk.writes("Sure? ").says();
    talk.types_shown("no")
        .presses("enter")
        .writes("\r\nDeleted: no\r\n");
    assert_eq!(talk.says(), "Deleted: no");
}

#[gpui_kit::test]
fn a_mark_at_the_end_of_a_line_is_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("Checking the disk").says();
    assert_eq!(talk.writes("...").says(), "");
    assert_eq!(talk.writes(" ✗").says(), "✗");
    talk.writes("\r\nAgain... ").says();
    assert_eq!(talk.writes("✓").says(), "✓");
}

#[gpui_kit::test]
fn the_same_answer_after_the_screen_was_cleared_is_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.types_shown("test")
        .presses("enter")
        .writes("\r\nok\r\n$ ")
        .says();
    talk.types_shown("clear;test").presses("enter");
    talk.writes("\r\n\x1b[H\x1b[2J\x1b[3Jok\r\n$ ");
    assert_eq!(talk.says(), "ok\n$");
    // Here the command takes a while before it clears.
    talk.types_shown("again")
        .presses("enter")
        .writes("\r\n")
        .says();
    talk.writes("\x1b[H\x1b[2J\x1b[3Jok\r\n$ ");
    assert_eq!(talk.says(), "ok\n$");
}

#[gpui_kit::test]
fn a_line_longer_than_the_window_is_not_said_when_it_was_typed(cx: &mut TestAppContext) {
    let words: String = (0..60).fold(String::new(), |words, number| {
        words + &format!("w{number},")
    });
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.pastes(&words).writes(&words);
    assert_eq!(talk.says(), "");
    talk.presses("enter").writes("\r\nfile\r\n$ ");
    assert_eq!(talk.says(), "file\n$");
    // It comes sign for sign, long after all of it was typed.
    talk.types(&words);
    for sign in words.chars() {
        talk.writes(&sign.to_string());
    }
    assert_eq!(talk.says(), "");
}

/// It took half a minute for one megabyte, and the window stood still.
#[gpui_kit::test]
fn a_huge_paste_costs_nothing(cx: &mut TestAppContext) {
    let words = "ab,cd ".repeat(1_000_000);
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    let begun = std::time::Instant::now();
    talk.pastes(&words).writes(&"ab,cd ".repeat(500));
    assert_eq!(talk.says(), "");
    assert!(
        begun.elapsed() < Duration::from_secs(5),
        "{:?}",
        begun.elapsed()
    );
}

#[gpui_kit::test]
fn a_paste_counts_once_the_program_gets_it(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.pastes("secret\n");
    assert_eq!(talk.hidden(), "secret");
    talk.hears(Happening::PasteWouldRun("secret\n".to_owned()));
    assert_eq!(talk.hidden(), "");
    // Tab leads to the button that pastes, because Enter alone says no.
    for key in ["tab", "enter"] {
        talk.region();
        talk.cx
            .update(|window, cx| gpui_kit::test::TestWindowExt::press(window, key, cx));
        talk.cx.run_until_parked();
    }
    assert_eq!(talk.hidden(), "secret");
    talk.pastes("secret");
    talk.hears(Happening::PasteTooLong);
    assert_eq!(talk.hidden(), "");
}

#[gpui_kit::test]
fn the_last_words_of_a_long_answer_are_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.screen = Screen::new(
        TerminalSize {
            columns: 100,
            lines: 40,
            ..SIZE
        },
        look::for_tests(),
    );
    let lines: String = (0..30).fold(String::new(), |lines, line| {
        lines + &format!("{line}{}\r\n", "a".repeat(90))
    });
    let said = talk.writes(&format!("first\r\n{lines}error")).says();
    assert_eq!(said.chars().count(), super::MOST);
    assert!(said.ends_with("error") && !said.contains("first"));
}

#[gpui_kit::test]
fn a_program_that_starts_again_begins_with_nothing(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("$ ").says();
    talk.types("secret");
    // The next start is on a thread of its own.
    talk.cx.executor().allow_parking();
    let panel = talk.panel.clone();
    let hidden = talk.cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel.state = State::CouldNotStart(Arc::new(
                wrensmith_process::StartError::NoTerminal(std::io::Error::other("a test")),
            ));
            panel.start_again(&crate::panel::StartAgain, window, cx);
            panel.reader.hidden()
        })
    });
    assert_eq!(hidden, "");
}

#[gpui_kit::test]
fn nothing_is_compared_when_nobody_listens(cx: &mut TestAppContext) {
    let mut talk = Talk::without_a_listener(cx);
    talk.writes("$ ").types("secret").writes("\r\nold\r\n$ ");
    let has_compared = |talk: &mut Talk| {
        talk.panel.read_with(talk.cx, |panel, _| {
            panel.reader.last != super::Lines::default()
        })
    };
    assert!(!has_compared(&mut talk));
    // The time wipes it all the same.
    assert_eq!(talk.hidden(), "secret");
    talk.later(6);
    assert_eq!(talk.hidden(), "");
    // What came before somebody listens is no news.
    talk.cx.simulate_accessibility_activation();
    assert_eq!(talk.says(), "");
    assert_eq!(talk.writes("new").says(), "new");
    assert!(has_compared(&mut talk));
}

#[test]
fn what_goes_between_the_threads_tells_no_text() {
    let secret = || "hunter2".to_owned();
    let paste = Command::Paste {
        text: secret(),
        agreed: true,
    };
    let copied = Happening::Copied {
        text: secret(),
        is_marked: false,
    };
    let key = Command::Key(Keystroke::parse("h").unwrap());
    for told in [
        format!("{:?}", Command::Text(secret())),
        format!("{paste:?} {key:?}"),
        format!("{copied:?} {:?}", Happening::PasteWouldRun(secret())),
    ] {
        assert!(!told.contains("hunter2") && !told.contains('"'), "{told}");
    }
}

#[gpui_kit::test]
fn a_window_that_grew_in_the_other_screen_says_no_old_lines(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    let old: String = (0..30).fold(String::new(), |lines, line| {
        lines + &format!("old{line}\r\n")
    });
    talk.writes(&format!("{old}$ ")).says();
    talk.writes("\x1b[?1049h\x1b[Heditor").says();
    talk.screen.resize(TerminalSize { lines: 12, ..SIZE });
    talk.writes("").says();
    assert_eq!(talk.writes("\x1b[?1049l").says(), "");
    assert_eq!(talk.writes("\r\nnew\r\n$ ").says(), "new\n$");
}

#[gpui_kit::test]
fn words_at_the_end_of_the_screen_stay_apart(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    let words = "a".repeat(29);
    talk.writes("$ ").says();
    let said = talk.writes(&format!("\r\n{words} bbbb\r\n")).says();
    assert_eq!(said, format!("{words} bbbb"));
}

#[gpui_kit::test]
fn a_search_in_the_place_of_the_question_is_not_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("\x1b[?1049h\x1b[Hone\r\ntwo\r\n:").says();
    // The program shows no key, and then the search at once.
    talk.types("j/l").writes("\r\x1b[K/l");
    assert_eq!((talk.says(), talk.hidden()), (String::new(), String::new()));
}

/// PowerShell hides the cursor while it writes, puts it at the start of the command, or writes all of it again.
#[gpui_kit::test]
fn a_shell_that_moves_the_cursor_for_each_key_is_silent(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("PS> ").says();
    talk.types("ec")
        .writes("\x1b[?25l")
        .writes("\x1b[1;5H")
        .writes("e")
        .writes("c\x1b[?25h");
    assert_eq!((talk.says(), talk.hidden()), (String::new(), String::new()));
    talk.types("h")
        .writes("\x1b[1;5H")
        .writes("ech")
        .writes("\x1b[1;8H");
    assert_eq!((talk.says(), talk.hidden()), (String::new(), String::new()));
    talk.types("o").writes("\x1b[1;5H\x1b[K").writes("echo");
    assert_eq!((talk.says(), talk.hidden()), (String::new(), String::new()));
    talk.types(" one")
        .writes("\x1b[?25l\x1b[1;5H\x1b[K")
        .writes("echo one")
        .writes("\x1b[?25h");
    talk.presses("enter").writes("\r\none\r\nPS> ");
    assert_eq!(talk.says(), "one\nPS>");
}

/// Its end stands below the line in which the person typed, so only the program tells that it cleared the screen.
#[gpui_kit::test]
fn a_longer_answer_after_the_screen_was_cleared_is_said(cx: &mut TestAppContext) {
    let mut talk = Talk::new(cx);
    talk.writes("one\r\n$ ").says();
    talk.types_shown("clear;list").presses("enter");
    talk.writes("\r\n\x1b[H\x1b[2J\x1b[3Jone\r\ntwo\r\nthree\r\n$ ");
    assert_eq!(talk.says(), "one\ntwo\nthree\n$");
}

/// Windows does not tell the terminal that a program emptied the screen. It empties each line.
#[gpui_kit::test]
fn a_screen_that_is_emptied_line_by_line_is_cleared(cx: &mut TestAppContext) {
    let empty: String = (1..=6).fold(String::new(), |all, line| {
        all + &format!("\x1b[{line};1H\x1b[K")
    });
    let mut talk = Talk::new(cx);
    talk.writes("PS> ").says();
    talk.types_shown("test")
        .presses("enter")
        .writes("\r\nok\r\nPS> ")
        .says();
    for _ in 0..2 {
        talk.types_shown("cls;test").presses("enter").writes("\r\n");
        talk.writes(&format!("{empty}\x1b[Hok\r\nPS> "));
        assert_eq!(talk.says(), "ok\nPS>");
    }
    // The upper lines can go before the others.
    talk.types_shown("cls;test").presses("enter").writes("\r\n");
    talk.writes("\x1b[1;1H\x1b[K")
        .writes(&format!("{empty}\x1b[H"));
    assert_eq!(talk.writes("ok\r\nPS> ").says(), "ok\nPS>");
    // A list in which the person chose something goes, and the command above it stays.
    talk.types_shown("choose")
        .presses("enter")
        .writes("\r\none\r\ntwo\r\n> ")
        .says();
    talk.types_shown("tw")
        .presses("enter")
        .writes("\x1b[2A\r\x1b[Jtwo\r\nPS> ");
    assert_eq!(talk.says(), "PS>");
}
