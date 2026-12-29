// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::answer::{self, BEGIN, END};
use super::{Environment, ShellError};
use crate::launch::{Blueprint, Input, Output, Started};

/// More than any real environment. Linux allows 128 KiB for one variable.
const LONGEST_ANSWER: usize = 4_000_000;

/// Tells the start files of the shell that nobody is looking, so that they can skip slow work.
const ASKING: &str = "WRENSMITH_ASKS_ENVIRONMENT";

/// Starts a program for the question. The caller keeps an eye on it, also when the app ends.
pub(super) type Launch<'a> = &'a dyn Fn(Blueprint) -> std::io::Result<Started>;

/// Asks the login shell for its environment.
///
/// The first try is a shell as in a terminal, because many people set their `PATH` in the
/// start file of one. When that gives no answer in two thirds of the time, a second try
/// leaves those files out. Then the problem of the first try comes with the answer.
pub(super) fn ask(
    shell: &Path,
    base: &Environment,
    home: &Path,
    limit: Duration,
    launch: Launch<'_>,
) -> Result<(Environment, Option<ShellError>), ShellError> {
    let begun = Instant::now();
    let first = ask_once(shell, base, home, limit.saturating_mul(2) / 3, launch, true);
    let problem = match first {
        Ok(environment) => return Ok((environment, None)),
        Err(problem) => problem,
    };
    let left = limit.saturating_sub(begun.elapsed());
    match ask_once(shell, base, home, left, launch, false) {
        Ok(environment) => Ok((environment, Some(problem))),
        // The first problem says more, because the second try had less to do.
        Err(_second) => Err(problem),
    }
}

fn ask_once(
    shell: &Path,
    base: &Environment,
    home: &Path,
    limit: Duration,
    launch: Launch<'_>,
    as_in_a_terminal: bool,
) -> Result<Environment, ShellError> {
    let mut environment = base.clone();
    environment.set(ASKING, "1");
    let blueprint = Blueprint {
        program: shell.into(),
        arguments: options(shell, as_in_a_terminal)
            .iter()
            .map(Into::into)
            .chain([question(shell).into()])
            .collect(),
        environment,
        folder: home.into(),
        // A question of a start file gets the end of its input as an answer.
        input: Input::Nothing,
        output: Output::Keep {
            bytes: LONGEST_ANSWER,
        },
        errors: Output::Ignore,
    };
    let begun = Instant::now();
    let started = launch(blueprint).map_err(ShellError::DidNotStart)?;
    let answer = started
        .output
        .kept()
        .and_then(|kept| kept.wait_for(limit, answer::read));
    // The output of a shell that fails can end a moment before the shell itself.
    let ended = if answer.is_none() {
        started.life.wait(limit.saturating_sub(begun.elapsed()))
    } else {
        None
    };
    // What the start files left running in this session goes with the shell.
    if let Err(error) = started.life.end(Duration::ZERO) {
        tracing::warn!(%error, "a shell that was asked for its environment did not end");
    }
    let mut answer = answer.ok_or(match ended {
        Some(ended) => ShellError::NoAnswer(ended),
        None => ShellError::TooSlow(limit),
    })?;
    for name in [ASKING, "_", "PWD", "OLDPWD"] {
        answer.remove(name);
    }
    match base.get("SHLVL") {
        Some(level) => answer.set("SHLVL", level),
        None => answer.remove("SHLVL"),
    }
    Ok(answer)
}

/// Returns the command that prints the environment between two marks.
///
/// Every known shell reads it the same way, because there is nothing to quote. In Nushell only
/// the last `echo` of a line prints, and `print` always does.
/// <https://www.nushell.sh/book/thinking_in_nu.html>
fn question(shell: &Path) -> String {
    let say = match name_of(shell) {
        "nu" => "print",
        _ => "echo",
    };
    format!("{say} {BEGIN}; /usr/bin/env -0; {say} {END}")
}

fn name_of(shell: &Path) -> &str {
    shell.file_name().and_then(OsStr::to_str).unwrap_or("")
}

/// Returns the options in front of the command, which are not the same for every shell.
fn options(shell: &Path, as_in_a_terminal: bool) -> &'static [&'static str] {
    match (name_of(shell), as_in_a_terminal) {
        // `-l` only works as the single option there: https://man.archlinux.org/man/tcsh.1
        ("csh" | "tcsh", true) => &["-i", "-c"],
        ("csh" | "tcsh", false) => &["-c"],
        ("pwsh", _) => &["-Login", "-Command"],
        (_, true) => &["-i", "-l", "-c"],
        (_, false) => &["-l", "-c"],
    }
}

/// Is what the system knows about the user, from the lines of `/etc/passwd`.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Account {
    pub(super) home: Option<PathBuf>,
    pub(super) shell: Option<PathBuf>,
}

impl Account {
    /// Reads the account of the user who runs the app.
    pub(super) fn of_the_user() -> Self {
        // NOTE: macOS and some networks keep users elsewhere. The variables `SHELL` and `HOME`
        // come first, so an unknown account only matters when those are missing.
        let lines = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        Self::in_lines(&lines, rustix::process::getuid().as_raw())
    }

    fn in_lines(lines: &str, user: u32) -> Self {
        let full = |path: Option<&str>| path.map(PathBuf::from).filter(|path| path.is_absolute());
        lines
            .lines()
            .map(|line| line.split(':').collect::<Vec<_>>())
            .find(|fields| fields.get(2).and_then(|id| id.parse().ok()) == Some(user))
            .map_or_default(|fields| Self {
                home: full(fields.get(5).copied()),
                shell: full(fields.get(6).copied()),
            })
    }
}

/// Returns the shell of the user, or `None` when nothing names one.
pub(super) fn of_the_user(environment: &Environment, account: &Account) -> Option<PathBuf> {
    environment
        .get("SHELL")
        .map(PathBuf::from)
        .filter(|shell| shell.is_absolute())
        .or_else(|| account.shell.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_of_the_user_is_found_by_its_number() {
        let lines =
            "root:x:0:0:root:/root:/bin/bash\nbroken\nme:x:1000:1000:Me,,,:/home/me:/usr/bin/zsh\n";
        assert_eq!(
            Account::in_lines(lines, 1000),
            Account {
                home: Some("/home/me".into()),
                shell: Some("/usr/bin/zsh".into()),
            }
        );
        assert_eq!(Account::in_lines(lines, 7), Account::default());
    }

    #[test]
    fn the_shell_of_the_environment_comes_first() {
        let account = Account {
            home: None,
            shell: Some("/bin/bash".into()),
        };
        let mut environment = Environment::default();
        assert_eq!(
            of_the_user(&environment, &account),
            Some("/bin/bash".into())
        );
        environment.set("SHELL", "/usr/bin/fish");
        assert_eq!(
            of_the_user(&environment, &account),
            Some("/usr/bin/fish".into())
        );
        environment.set("SHELL", "zsh");
        assert_eq!(
            of_the_user(&environment, &account),
            Some("/bin/bash".into())
        );
    }

    #[test]
    fn nushell_prints_and_the_others_echo() {
        assert!(question(Path::new("/opt/homebrew/bin/nu")).starts_with("print _"));
        assert!(question(Path::new("/usr/bin/fish")).starts_with("echo _"));
    }

    #[test]
    fn a_c_shell_gets_no_login_option() {
        assert_eq!(options(Path::new("/bin/tcsh"), true), ["-i", "-c"]);
        assert_eq!(options(Path::new("/bin/zsh"), true), ["-i", "-l", "-c"]);
        assert_eq!(options(Path::new("/bin/zsh"), false), ["-l", "-c"]);
    }
}
