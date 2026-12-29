// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use super::Environment;
#[cfg(unix)]
use super::{appimage, shell};
use crate::ending::Ended;

/// Says why the login shell gave no environment.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ShellError {
    /// Nothing says which shell the user has.
    #[error("no login shell is set for this user")]
    NoShell,
    /// The shell could not be started.
    #[error("the login shell did not start")]
    DidNotStart(#[source] std::io::Error),
    /// The shell was still busy after this time.
    #[error("the login shell gave no answer within {} seconds", .0.as_secs_f32())]
    TooSlow(Duration),
    /// The shell ended without telling its environment.
    #[error("the login shell ended without an answer ({0})")]
    NoAnswer(Ended),
    /// The present values in the registry of Windows could not be read.
    #[error("the environment in the registry could not be read")]
    Registry(#[source] std::io::Error),
}

/// Says where the environment comes from that programs get.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Source {
    /// The environment that the app was started with, with the usual folders for tools.
    TheApp,
    /// The login shell of the user, without the start files for a terminal such as `.zshrc`.
    LoginShellWithoutTerminal,
    /// The login shell of the user, as in a terminal.
    LoginShell,
    /// The present values of the user and the computer, on Windows.
    Registry,
}

/// Says what went wrong with the last question for the environment.
///
/// Tell the user: a tool that they installed can be missing because of it.
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EnvironmentProblem {
    /// The shell gave no answer as in a terminal, for example because a `.zshrc` is slow. It
    /// did answer without those files, so what they add to `PATH` is missing.
    #[error("the start files for a terminal were left out")]
    StartFilesLeftOut(#[source] Arc<ShellError>),
    /// There was no answer at all, so programs get the environment of the app.
    #[error("programs get the environment of the app")]
    NoAnswer(#[source] Arc<ShellError>),
    /// A new question had a worse answer than an earlier one, so the earlier one stays. A tool
    /// that was installed since is not found.
    #[error("programs still get the environment of an earlier question")]
    StillTheEarlierAnswer(#[source] Arc<ShellError>),
}

/// Is where the environment comes from, and what went wrong.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Origin {
    /// Where the environment comes from that programs get now.
    pub source: Source,
    /// What went wrong with the last question, or `None` when all went well.
    pub problem: Option<EnvironmentProblem>,
}

/// Is an answer to the question for the environment.
#[derive(Clone, Debug)]
pub(crate) struct Answer {
    pub(crate) environment: Environment,
    pub(crate) origin: Origin,
}

impl Answer {
    fn new(environment: Environment, source: Source, problem: Option<EnvironmentProblem>) -> Self {
        Self {
            environment,
            origin: Origin { source, problem },
        }
    }

    /// Chooses between the answer that programs get now and a new one.
    fn after(self, earlier: Option<&Self>) -> Self {
        let cause = match &self.origin.problem {
            Some(
                EnvironmentProblem::StartFilesLeftOut(cause)
                | EnvironmentProblem::NoAnswer(cause)
                | EnvironmentProblem::StillTheEarlierAnswer(cause),
            ) => Arc::clone(cause),
            None => return self,
        };
        match earlier {
            Some(earlier) if earlier.origin.source > self.origin.source => Self::new(
                earlier.environment.clone(),
                earlier.origin.source,
                Some(EnvironmentProblem::StillTheEarlierAnswer(cause)),
            ),
            _ => self,
        }
    }
}

#[derive(Debug)]
enum State {
    /// The first question has no answer yet.
    Asking,
    /// This is the last answer. A new question can be open.
    Known { answer: Arc<Answer>, asking: bool },
}

/// Keeps the environment of the user.
#[derive(Debug)]
pub(crate) struct Store {
    state: Mutex<State>,
    changed: Condvar,
}

impl Store {
    /// Makes a store that waits for its first answer.
    pub(crate) fn asking() -> Self {
        Self {
            state: Mutex::new(State::Asking),
            changed: Condvar::new(),
        }
    }

    /// Says whether a new question may start, and notes that it does.
    pub(crate) fn begin_again(&self) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match &mut *state {
            State::Asking | State::Known { asking: true, .. } => false,
            State::Known { asking, .. } => {
                *asking = true;
                true
            }
        }
    }

    /// Takes a new answer, unless an earlier one is better.
    pub(crate) fn answered(&self, answer: Answer) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let earlier = match &*state {
            State::Asking => None,
            State::Known { answer, .. } => Some(Arc::clone(answer)),
        };
        *state = State::Known {
            answer: Arc::new(answer.after(earlier.as_deref())),
            asking: false,
        };
        drop(state);
        self.changed.notify_all();
    }

    /// Returns the last answer, or `None` when there is none yet.
    pub(crate) fn known(&self) -> Option<Arc<Answer>> {
        match &*self.state.lock().unwrap_or_else(PoisonError::into_inner) {
            State::Asking => None,
            State::Known { answer, .. } => Some(Arc::clone(answer)),
        }
    }

    /// Waits for the first answer. The question has a time limit, so this has one too.
    pub(crate) fn wait(&self) -> Arc<Answer> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let State::Known { answer, .. } = &*state {
                return Arc::clone(answer);
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Waits until no question is open. The question has a time limit, so this has one too.
    pub(crate) fn wait_until_answered(&self) -> Arc<Answer> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let State::Known {
                answer,
                asking: false,
            } = &*state
            {
                return Arc::clone(answer);
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Finds out which environment the user's own programs get.
#[cfg(unix)]
pub(crate) fn ask(of_the_app: &Environment, limit: Duration, launch: shell::Launch<'_>) -> Answer {
    let account = shell::Account::of_the_user();
    let mut base = of_the_app.clone();
    appimage::clean(&mut base, account.home.as_deref());
    // A window manager hands these to the app for its own first window only.
    for once in [
        "DESKTOP_STARTUP_ID",
        "XDG_ACTIVATION_TOKEN",
        "PWD",
        "OLDPWD",
    ] {
        base.remove(once);
    }
    let home = base
        .get("HOME")
        .map(std::path::PathBuf::from)
        .filter(|home| home.is_absolute())
        .or_else(|| account.home.clone());
    let answer = shell::of_the_user(&base, &account)
        .ok_or(ShellError::NoShell)
        .and_then(|shell| {
            let folder = home.as_deref().unwrap_or(std::path::Path::new("/"));
            shell::ask(&shell, &base, folder, limit, launch)
        });
    match answer {
        Ok((environment, None)) => Answer::new(environment, Source::LoginShell, None),
        Ok((environment, Some(problem))) => {
            tracing::warn!(%problem, "the start files for a terminal were left out");
            let problem = EnvironmentProblem::StartFilesLeftOut(Arc::new(problem));
            let source = Source::LoginShellWithoutTerminal;
            Answer::new(environment, source, Some(problem))
        }
        Err(problem) => {
            tracing::warn!(%problem, "the login shell did not tell its environment");
            add_usual_folders(&mut base, home.as_deref());
            let problem = EnvironmentProblem::NoAnswer(Arc::new(problem));
            Answer::new(base, Source::TheApp, Some(problem))
        }
    }
}

/// Finds out which environment the user's own programs get.
#[cfg(windows)]
pub(crate) fn ask(of_the_app: &Environment) -> Answer {
    match super::registry::read() {
        Ok((computer, user)) => {
            let environment = super::present::joined(of_the_app, &computer, &user);
            Answer::new(environment, Source::Registry, None)
        }
        Err(problem) => {
            tracing::warn!(%problem, "the registry did not tell the environment");
            let problem = EnvironmentProblem::NoAnswer(Arc::new(ShellError::Registry(problem)));
            Answer::new(of_the_app.clone(), Source::TheApp, Some(problem))
        }
    }
}

/// Adds the folders where tools usually are, behind the ones that `PATH` has.
#[cfg(unix)]
fn add_usual_folders(environment: &mut Environment, home: Option<&std::path::Path>) {
    let mut folders = environment.path_folders();
    let of_the_user = [".cargo/bin", ".local/bin"];
    let of_the_computer = [
        "/opt/homebrew/bin",
        "/home/linuxbrew/.linuxbrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/snap/bin",
    ];
    let usual = of_the_user
        .iter()
        .filter_map(|folder| Some(home?.join(folder)))
        .chain(of_the_computer.iter().map(std::path::PathBuf::from));
    for folder in usual {
        if folder.is_dir() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    match std::env::join_paths(folders) {
        Ok(path) => environment.set("PATH", path),
        // NOTE: a home folder with a colon in its name cannot stand in `PATH` at all, so the
        // environment stays as it was.
        Err(error) => tracing::warn!(%error, "the usual folders were not added"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tool: &str, source: Source) -> Answer {
        let mut environment = Environment::default();
        environment.set("PATH", tool);
        let cause = Arc::new(ShellError::NoShell);
        let problem = match source {
            Source::TheApp => Some(EnvironmentProblem::NoAnswer(cause)),
            Source::LoginShellWithoutTerminal => Some(EnvironmentProblem::StartFilesLeftOut(cause)),
            Source::LoginShell | Source::Registry => None,
        };
        Answer::new(environment, source, problem)
    }

    #[test]
    fn a_worse_answer_never_takes_the_place_of_a_better_one() {
        use Source::{LoginShell, LoginShellWithoutTerminal, Registry, TheApp};
        for (first, second, stays) in [
            (LoginShell, TheApp, true),
            (LoginShell, LoginShellWithoutTerminal, true),
            (LoginShellWithoutTerminal, TheApp, true),
            (Registry, TheApp, true),
            (LoginShellWithoutTerminal, LoginShellWithoutTerminal, false),
            (TheApp, TheApp, false),
            (TheApp, LoginShellWithoutTerminal, false),
            (LoginShellWithoutTerminal, LoginShell, false),
        ] {
            let store = Store::asking();
            store.answered(answer("first", first));
            assert!(store.begin_again());
            store.answered(answer("second", second));
            let now = store.wait_until_answered();
            let (tool, source) = if stays {
                ("first", first)
            } else {
                ("second", second)
            };
            assert_eq!(now.environment.get("PATH"), Some(tool.as_ref()));
            assert_eq!(now.origin.source, source);
            let earlier = matches!(
                now.origin.problem,
                Some(EnvironmentProblem::StillTheEarlierAnswer(_))
            );
            assert_eq!(earlier, stays, "{first:?} {second:?}");
        }
    }
}
