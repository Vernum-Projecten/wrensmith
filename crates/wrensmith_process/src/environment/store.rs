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
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Source {
    /// The login shell of the user, on macOS and Linux.
    LoginShell,
    /// The present values of the user and the computer, on Windows.
    Registry,
    /// The environment that the app was started with, because of this problem.
    ///
    /// The usual folders for tools are added to its `PATH`. Tell the user: a tool that is
    /// installed somewhere else is not found.
    TheApp(Arc<ShellError>),
}

/// Is the last answer.
#[derive(Clone, Debug)]
pub(crate) struct Answer {
    pub(crate) environment: Environment,
    pub(crate) source: Source,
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

    pub(crate) fn answered(&self, answer: Answer) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = State::Known {
            answer: Arc::new(answer),
            asking: false,
        };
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
        Ok(environment) => Answer {
            environment,
            source: Source::LoginShell,
        },
        Err(problem) => {
            tracing::warn!(%problem, "programs get the environment of the app");
            add_usual_folders(&mut base, home.as_deref());
            Answer {
                environment: base,
                source: Source::TheApp(Arc::new(problem)),
            }
        }
    }
}

/// Finds out which environment the user's own programs get.
#[cfg(windows)]
pub(crate) fn ask(of_the_app: &Environment) -> Answer {
    match super::registry::read() {
        Ok((computer, user)) => Answer {
            environment: super::present::joined(of_the_app, &computer, &user),
            source: Source::Registry,
        },
        Err(problem) => {
            tracing::warn!(%problem, "programs get the environment of the app");
            Answer {
                environment: of_the_app.clone(),
                source: Source::TheApp(Arc::new(ShellError::Registry(problem))),
            }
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
