// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nix::unistd::{Uid, User};

use super::answer::{self, BEGIN, END};
use super::{Environment, ShellError};
use crate::launch::{Blueprint, Input, Output, Started};

/// More than any real environment. Linux allows 128 KiB for one variable.
const LONGEST_ANSWER: usize = 4_000_000;

/// Tells the start files of the shell that nobody is looking, so that they can skip slow work.
const ASKING: &str = "WRENSMITH_ASKS_ENVIRONMENT";

/// Starts a program for the question. The caller keeps an eye on it, also when the app ends.
pub(super) type Launch<'a> = &'a dyn Fn(&Blueprint) -> std::io::Result<Started>;

/// Asks the login shell for its environment.
///
/// The first try is a shell as in a terminal, because many people set their `PATH` in the
/// start file of one. When that gives no answer in two thirds of the time, a second try
/// leaves those files out. Then the problem of the first try comes with the answer.
///
/// The limit counts from the moment that the shell runs. The system can hold up the start
/// itself, and the caller has a limit for that.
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
    let started = launch(&blueprint).map_err(ShellError::DidNotStart)?;
    let answer = started
        .output
        .kept()
        .and_then(|kept| kept.wait_for(limit.saturating_sub(begun.elapsed()), answer::read));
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

/// Is what the system knows about the user.
#[derive(Default, Debug)]
pub(super) struct Account {
    pub(super) home: Option<PathBuf>,
    pub(super) shell: Option<PathBuf>,
}

impl Account {
    /// Asks the system, which also knows the users of macOS and of a company network.
    ///
    /// That can wait for a server on the network.
    /// <https://man7.org/linux/man-pages/man3/getpwnam.3.html>
    pub(super) fn of_the_user() -> Self {
        let full = |path: PathBuf| Some(path).filter(|path| path.is_absolute());
        match User::from_uid(Uid::current()) {
            Ok(Some(user)) => Self {
                home: full(user.dir),
                shell: full(user.shell),
            },
            Ok(None) => Self::default(),
            Err(error) => {
                tracing::warn!(%error, "the system did not tell the account of the user");
                Self::default()
            }
        }
    }
}

/// Returns the shell of the user, or `None` when nothing names one. It can wait for a server.
pub(crate) fn shell_of_the_user(environment: &Environment) -> Option<PathBuf> {
    of_the_user(environment, &Account::of_the_user())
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

    /// Reads nothing in the home folder. A user of macOS is not in `/etc/passwd`.
    #[test]
    fn the_system_knows_the_user_who_runs_this() {
        let account = Account::of_the_user();
        assert!(account.home.is_some() && account.shell.is_some());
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
