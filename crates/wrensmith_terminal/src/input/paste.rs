// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::screen::Modes;

/// The most text that is pasted at once. Nobody reads more, and the program would need minutes.
const LONGEST: usize = 16 * 1024 * 1024;

/// Is pasted text on its way to the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pasted {
    /// The program gets this.
    Ready(Vec<u8>),
    /// It would run at once, so the person has to see it first. This is the text without the signs
    /// that nobody can see.
    WouldRun(String),
    /// There is more of it than a terminal can take.
    TooLong,
}

/// Prepares text of the clipboard, which can come from any web page.
///
/// `agreed` says that it may run: the person said so, or the program with the keyboard is known to
/// tell pasted text from typed text. A sequence alone does not say it, because a file that is shown
/// can hold one.
///
/// Control characters never go to the program, because a page can hide them in the text that
/// somebody copies. A line that ends would run in a shell that does not know pasting, so the
/// person has to agree first.
/// <https://invisible-island.net/xterm/xterm-paste64.html>
pub(crate) fn prepare(text: &str, modes: Modes, agreed: bool) -> Pasted {
    if text.len() > LONGEST {
        return Pasted::TooLong;
    }
    let text: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|sign| !sign.is_control() || matches!(sign, '\n' | '\t'))
        .collect();
    if text.contains('\n') && !agreed {
        return Pasted::WouldRun(text);
    }
    // The Enter key sends this, and programs expect it from pasting too.
    let text = text.replace('\n', "\r");
    Pasted::Ready(if modes.knows_pasting() {
        [b"\x1b[200~", text.as_bytes(), b"\x1b[201~"].concat()
    } else {
        text.into_bytes()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::for_tests;
    use crate::screen::Screen;

    fn modes(asked: &str) -> Modes {
        let size = wrensmith_process::TerminalSize {
            columns: 9,
            lines: 2,
            width: 0,
            height: 0,
        };
        let mut screen = Screen::new(size, for_tests());
        screen.feed(asked.as_bytes());
        screen.modes()
    }

    #[test]
    fn a_line_that_ends_never_runs_by_itself() {
        let shell = modes("");
        assert_eq!(prepare("ls", shell, false), Pasted::Ready(b"ls".to_vec()));
        for text in ["ls\n", "ls\r", "ls\r\n"] {
            let asked = prepare(text, shell, false);
            assert_eq!(asked, Pasted::WouldRun("ls\n".into()), "{text:?}");
        }
        assert_eq!(
            prepare("ls\r\nb", shell, true),
            Pasted::Ready(b"ls\rb".to_vec())
        );
    }

    /// Any file that is shown can hold the sequence.
    #[test]
    fn the_sequence_alone_lets_nothing_run() {
        let asked = prepare("ls\n", modes("\x1b[?2004h"), false);
        assert_eq!(asked, Pasted::WouldRun("ls\n".into()));
    }

    #[test]
    fn nothing_leaves_the_marks_around_pasted_text() {
        let knows = modes("\x1b[?2004h");
        let text = "a\x1b[201~\nevil\u{9b}201~\x03\x07\tb";
        assert_eq!(
            prepare(text, knows, true),
            Pasted::Ready(b"\x1b[200~a[201~\revil201~\tb\x1b[201~".to_vec())
        );
    }

    #[test]
    fn a_huge_text_is_refused() {
        let text = "a".repeat(LONGEST + 1);
        assert_eq!(prepare(&text, modes(""), true), Pasted::TooLong);
    }
}
