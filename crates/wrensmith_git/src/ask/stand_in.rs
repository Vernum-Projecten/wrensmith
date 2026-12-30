// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::io::Write as _;
use std::process::ExitCode;

use wrensmith_link::channel::{Address, Stream};

use super::wire::{Answers, Asks, hear, say};

/// The variable that tells the app where to bring a question of Git.
///
/// Hooks and helpers of Git see it too. All that they can do with it is to ask the person something.
pub const VARIABLE: &str = "WRENSMITH_GIT_QUESTIONS";

/// What the `main` function of the app has to do.
#[derive(Debug)]
pub enum Begin {
    /// Go on as the app.
    AsTheApp(Ready),
    /// End with this code. Git has its answer.
    End(ExitCode),
}

/// Shows that the `main` function of the app answers for Git.
///
/// [`GitProgram::open`](crate::GitProgram::open) asks for it. Without that call, each question of Git
/// would open one more window of the app.
#[derive(Clone, Copy, Debug)]
pub struct Ready(());

/// Asks the app that runs, when Git started this process to ask something.
///
/// Call it at the start of `main`, right after `wrensmith_process::guard::stand_when_asked` and before
/// anything is printed. `address` is the value of [`VARIABLE`].
///
/// ```no_run
/// use std::process::ExitCode;
/// use wrensmith_git::ask::{Begin, VARIABLE, answer_for_git};
///
/// fn main() -> ExitCode {
///     let ready = match answer_for_git(std::env::args_os(), std::env::var_os(VARIABLE)) {
///         Begin::End(code) => return code,
///         Begin::AsTheApp(ready) => ready,
///     };
/// #   drop(ready);
///     ExitCode::SUCCESS
/// }
/// ```
#[must_use = "the program has to end when it answered for Git"]
pub fn answer_for_git(
    arguments: impl IntoIterator<Item = OsString>,
    address: Option<OsString>,
) -> Begin {
    let mut arguments = arguments.into_iter().skip(1);
    // Git and SSH give one argument. A hook that starts the app gives none, or a full path to open.
    let (Some(words), None, Some(address)) = (arguments.next(), arguments.next(), address) else {
        return Begin::AsTheApp(Ready(()));
    };
    if std::path::Path::new(&words).is_absolute() {
        return Begin::AsTheApp(Ready(()));
    }
    let hint = std::env::var("SSH_ASKPASS_PROMPT").ok();
    let words = words.to_string_lossy().into_owned();
    // An error has nowhere to go. Git says that it got no answer.
    match ask(&Asks { words, hint }, &address) {
        Ok(Some(answer)) => {
            let mut out = std::io::stdout().lock();
            let written = writeln!(out, "{answer}").and_then(|()| out.flush());
            Begin::End(written.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS))
        }
        Ok(None) | Err(_) => Begin::End(ExitCode::FAILURE),
    }
}

fn ask(asks: &Asks, address: &OsString) -> std::io::Result<Option<String>> {
    let address = Address::given(address.to_string_lossy().into_owned());
    let stream = Stream::connect(&address)?;
    say(&stream, asks)?;
    hear::<Answers>(&stream).map(|answers| answers.answer)
}
