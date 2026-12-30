// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Programs, StartError};
use crate::environment::Environment;
use crate::request::Start;
use crate::terminal::{self, InTerminal, TerminalSize};

/// How the variables begin in which another terminal says what it is. The app has them when somebody
/// started it there, and a program would believe that it runs there too.
///
/// Each terminal puts its own name first, so a new variable of it goes too.
const OF_TERMINALS: [&str; 12] = [
    "ALACRITTY_",
    "GHOSTTY_",
    "ITERM_",
    "KITTY_",
    "KONSOLE_",
    "TERM_",
    "VSCODE_",
    "VTE_",
    "WARP_",
    "WEZTERM_",
    "WT_",
    "ZELLIJ",
];

/// The ones without the name of their terminal in front, and those of programs that have a terminal
/// inside. `TMUX_TMPDIR` and `NVIM_APPNAME` are settings of the user, so these have no rule.
const MORE_OF_TERMINALS: [&str; 15] = [
    "COLUMNS",
    "GNOME_TERMINAL_SCREEN",
    "GNOME_TERMINAL_SERVICE",
    "INSIDE_EMACS",
    "LC_TERMINAL",
    "LC_TERMINAL_VERSION",
    "LINES",
    "NVIM",
    "NVIM_LISTEN_ADDRESS",
    "STY",
    "TERMCAP",
    "TERMINAL_EMULATOR",
    "TMUX",
    "TMUX_PANE",
    "WINDOWID",
];

/// Says whether a variable tells about the terminal in which the app was started.
fn is_of_a_terminal(name: &str) -> bool {
    let name = if cfg!(windows) {
        name.to_ascii_uppercase()
    } else {
        name.to_owned()
    };
    // `KITTY_CONFIG_DIRECTORY` and `WEZTERM_CONFIG_FILE` are settings of the user.
    let begins = OF_TERMINALS.iter().any(|start| name.starts_with(start));
    begins && !name.contains("CONFIG") || MORE_OF_TERMINALS.contains(&name.as_str())
}

/// Returns the names of the variables that tell about another terminal.
fn of_other_terminals(environment: &Environment) -> Vec<String> {
    let mut names: Vec<String> = environment
        .iter()
        .filter_map(|(name, _)| name.to_str())
        .filter(|name| is_of_a_terminal(name))
        .map(str::to_owned)
        .collect();
    // VS Code lets Git ask for a password through a program that needs the variables above.
    if environment.get("VSCODE_GIT_ASKPASS_MAIN").is_some() {
        names.push("GIT_ASKPASS".into());
    }
    names
}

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
        let (has_language, of_terminals) = {
            let answer = self.inner.store.wait();
            (
                has_language(&answer.environment),
                of_other_terminals(&answer.environment),
            )
        };
        start
            .environment
            .extend(of_terminals.into_iter().map(|name| (name.into(), None)));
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
        let (name, _, blueprint) = self.inner.prepare(start)?;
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
        let (_, is_batch, blueprint) = self.inner.prepare(start)?;
        let list = std::sync::Arc::clone(&self.inner.list);
        terminal::open(
            size,
            &blueprint,
            is_batch,
            &self.inner.setup.environment,
            move |process, id| list.adopt(process, id),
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

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    #[test]
    fn what_another_terminal_says_goes_and_the_settings_of_the_user_stay() {
        let names = [
            "GHOSTTY_RESOURCES_DIR",
            "GIT_ASKPASS",
            "LC_TERMINAL",
            "NVIM",
            "STY",
            "TERM_SESSION_ID",
            "TMUX",
            "VSCODE_GIT_ASKPASS_MAIN",
            "WT_SESSION",
            "KITTY_CONFIG_DIRECTORY",
            "LC_ALL",
            "NVIM_APPNAME",
            "TERMINFO",
            "TMUX_TMPDIR",
        ];
        let environment: Environment = names
            .iter()
            .map(|name| (OsString::from(name), OsString::from("1")))
            .collect();
        let mut gone = of_other_terminals(&environment);
        gone.sort();
        assert_eq!(gone, names[..9]);

        let without: Environment = [("GIT_ASKPASS".into(), "mine".into())]
            .into_iter()
            .collect();
        assert_eq!(of_other_terminals(&without), [""; 0]);
    }
}
