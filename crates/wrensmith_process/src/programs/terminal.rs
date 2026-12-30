// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Programs, StartError};
use crate::environment::Environment;
use crate::request::Start;
use crate::terminal::{self, InTerminal, TerminalSize};

/// Variables in which another terminal says what it is. A program would believe that it runs there.
const OF_OTHER_TERMINALS: [&str; 16] = [
    "ALACRITTY_LOG",
    "ALACRITTY_SOCKET",
    "ALACRITTY_WINDOW_ID",
    "COLUMNS",
    "GNOME_TERMINAL_SCREEN",
    "ITERM_SESSION_ID",
    "KITTY_WINDOW_ID",
    "KONSOLE_VERSION",
    "LINES",
    "TERMCAP",
    "TERM_SESSION_ID",
    "VTE_VERSION",
    "WEZTERM_PANE",
    "WINDOWID",
    "WT_PROFILE_ID",
    "WT_SESSION",
];

impl Programs {
    /// Starts a program in a terminal. This waits for the first environment, so call it in the
    /// background.
    ///
    /// The rules are those of [`Programs::start`]. Input and output of the [`Start`] do not count,
    /// because the terminal is both. The program hears through `TERM` and `COLORTERM` that the
    /// terminal works like `xterm` and has all colors. A [`Start`] that sets a variable itself wins.
    ///
    /// # Errors
    ///
    /// Returns a [`StartError`] that says what was wrong. Nothing runs then.
    pub fn start_in_terminal(
        &self,
        mut start: Start,
        size: TerminalSize,
    ) -> Result<InTerminal, StartError> {
        let of_the_start = std::mem::take(&mut start.environment);
        let has_language = {
            let answer = self.inner.store.wait();
            has_language(&answer.environment)
        };
        for name in OF_OTHER_TERMINALS {
            start = start.unset(name);
        }
        start = start
            .set("TERM", crate::Word::fixed("xterm-256color"))
            .set("COLORTERM", crate::Word::fixed("truecolor"))
            .set("TERM_PROGRAM", crate::Word::fixed("Wrensmith"))
            .set(
                "TERM_PROGRAM_VERSION",
                crate::Word::fixed(env!("CARGO_PKG_VERSION")),
            );
        // An app that is not started from a terminal has no language on macOS, and then programs
        // show question marks for every sign outside English.
        if cfg!(unix) && !has_language {
            let utf_8 = if cfg!(target_os = "macos") {
                "UTF-8"
            } else {
                "C.UTF-8"
            };
            start = start.set("LC_CTYPE", crate::Word::fixed(utf_8));
        }
        start.environment.extend(of_the_start);
        self.open_terminal(start, size)
    }

    #[cfg(unix)]
    fn open_terminal(&self, start: Start, size: TerminalSize) -> Result<InTerminal, StartError> {
        let (name, _, blueprint) = self.prepare(start)?;
        terminal::open(size, StartError::NoTerminal, |theirs| {
            self.inner
                .list
                .launch_in_terminal(&name, &blueprint, theirs)
                .map_err(|error| super::did_not_start(&blueprint, error))
        })?
        .ok_or(StartError::Closing)
    }

    #[cfg(windows)]
    fn open_terminal(&self, start: Start, size: TerminalSize) -> Result<InTerminal, StartError> {
        let (_, is_batch, blueprint) = self.prepare(start)?;
        let list = std::sync::Arc::clone(&self.inner.list);
        terminal::open(
            size,
            &blueprint,
            is_batch,
            &self.inner.setup.environment,
            move |process| list.adopt(process),
        )
    }
}

/// Says whether the environment names the signs that programs may write.
///
/// <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap08.html>
fn has_language(environment: &Environment) -> bool {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .any(|name| environment.get(name).is_some_and(|value| !value.is_empty()))
}
