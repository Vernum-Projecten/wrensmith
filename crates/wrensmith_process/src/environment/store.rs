// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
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

impl Origin {
    /// Says whether programs get all that the person has set.
    ///
    /// Otherwise a program that is not found can be there all the same, in a folder that only the missing part
    /// names. Never say then that it is not installed. Show how to get it as well, because it can be missing too.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        // Every problem leaves something out, and a new kind of problem does so too.
        self.problem.is_none()
    }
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

    /// Returns the environment of the app for a setup that asks nobody.
    pub(crate) fn as_it_is(environment: Environment) -> Self {
        Self::new(environment, Source::TheApp, None)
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

/// The number of the question that a new [`Store`] waits for.
pub(crate) const FIRST: u64 = 0;

#[derive(Debug)]
enum State {
    /// The first question has no answer yet.
    Asking,
    /// This is the last answer, and how far the newest question is.
    Known {
        answer: Arc<Answer>,
        /// The first question has the number 0.
        number: u64,
        question: Question,
    },
}

/// Says how far a question for the environment is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    Open,
    /// Its time is up and nobody waits for it any more. It can still answer.
    Late,
    Answered,
}

impl State {
    fn is_open(&self, asked: u64) -> bool {
        match self {
            Self::Asking => asked == FIRST,
            Self::Known {
                number, question, ..
            } => *number == asked && *question == Question::Open,
        }
    }

    /// Takes a new answer, unless an earlier one is better.
    fn take(&mut self, answer: Answer, question: Question) {
        let (earlier, number) = match &*self {
            Self::Asking => (None, FIRST),
            Self::Known { answer, number, .. } => (Some(Arc::clone(answer)), *number),
        };
        *self = Self::Known {
            answer: Arc::new(answer.after(earlier.as_deref())),
            number,
            question,
        };
    }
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

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that a new question starts and returns its number, or `None` when it may not.
    ///
    /// Only one runs at a time. A late one counts, because whatever holds it would hold the
    /// next one too.
    pub(crate) fn begin_again(&self) -> Option<u64> {
        match &mut *self.lock() {
            State::Known {
                question, number, ..
            } if *question == Question::Answered => {
                *question = Question::Open;
                *number = number.saturating_add(1);
                Some(*number)
            }
            State::Asking | State::Known { .. } => None,
        }
    }

    /// Takes a new answer, unless an earlier one is better.
    pub(crate) fn answered(&self, answer: Answer) {
        self.lock().take(answer, Question::Answered);
        self.changed.notify_all();
    }

    /// Asks in a thread of its own, and takes `instead` when that needs longer than `limit`.
    ///
    /// So every question has an answer in time, also when the system itself does not return,
    /// as with a shell on a disk that does not answer. An answer that comes later still counts.
    pub(crate) fn ask_within(
        self: &Arc<Self>,
        number: u64,
        limit: Duration,
        instead: impl FnOnce() -> Answer,
        ask: impl FnOnce() -> Answer + Send + 'static,
    ) {
        let store = Arc::clone(self);
        let asking = thread::Builder::new()
            .name("login shell".into())
            .spawn(move || store.answered(ask()));
        if let Err(error) = asking {
            tracing::warn!(%error, "nobody asks for the environment");
            return self.answered(instead());
        }
        let (mut state, waited) = self
            .changed
            .wait_timeout_while(self.lock(), limit, |state| state.is_open(number))
            .unwrap_or_else(PoisonError::into_inner);
        if waited.timed_out() {
            state.take(instead(), Question::Late);
            drop(state);
            self.changed.notify_all();
        }
    }

    /// Returns the last answer, or `None` when there is none yet.
    pub(crate) fn known(&self) -> Option<Arc<Answer>> {
        match &*self.lock() {
            State::Asking => None,
            State::Known { answer, .. } => Some(Arc::clone(answer)),
        }
    }

    /// Waits for the first answer, which [`Store::ask_within`] gives in time.
    pub(crate) fn wait(&self) -> Arc<Answer> {
        let mut state = self.lock();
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

    /// Waits until no question is open. [`Store::ask_within`] sees to that in time.
    pub(crate) fn wait_until_answered(&self) -> Arc<Answer> {
        let mut state = self.lock();
        loop {
            if let State::Known {
                answer,
                question: Question::Late | Question::Answered,
                ..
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
    let (base, home) = without_the_app(of_the_app, account.home.as_deref());
    let answer = shell::of_the_user(&base, &account)
        .ok_or(ShellError::NoShell)
        .and_then(|shell| {
            let folder = home.as_deref().unwrap_or(Path::new("/"));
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
            of_the_app_instead(base, home.as_deref(), problem)
        }
    }
}

/// Returns what programs get when the question took too long. It asks the system nothing,
/// because that could be what takes long.
#[cfg(unix)]
pub(crate) fn too_late(of_the_app: &Environment, limit: Duration) -> Answer {
    let (base, home) = without_the_app(of_the_app, None);
    of_the_app_instead(base, home.as_deref(), ShellError::TooSlow(limit))
}

/// Returns what programs get when the question took too long.
#[cfg(windows)]
pub(crate) fn too_late(of_the_app: &Environment, _limit: Duration) -> Answer {
    let problem = ShellError::Registry(std::io::ErrorKind::TimedOut.into());
    let problem = EnvironmentProblem::NoAnswer(Arc::new(problem));
    Answer::new(of_the_app.clone(), Source::TheApp, Some(problem))
}

/// Returns the environment of the app without what is only meant for the app, and the home
/// folder. `home` is the one that the system knows.
#[cfg(unix)]
fn without_the_app(
    of_the_app: &Environment,
    home: Option<&Path>,
) -> (Environment, Option<PathBuf>) {
    let mut base = of_the_app.clone();
    appimage::clean(&mut base, home);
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
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .or_else(|| home.map(Path::to_path_buf));
    (base, home)
}

#[cfg(unix)]
fn of_the_app_instead(mut base: Environment, home: Option<&Path>, problem: ShellError) -> Answer {
    add_usual_folders(&mut base, home);
    let problem = EnvironmentProblem::NoAnswer(Arc::new(problem));
    Answer::new(base, Source::TheApp, Some(problem))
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
///
/// It does not look whether they exist. A missing one does no harm in `PATH`, and a look at a
/// disk that does not answer would hold everything up.
#[cfg(unix)]
fn add_usual_folders(environment: &mut Environment, home: Option<&Path>) {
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
        .chain(of_the_computer.iter().map(PathBuf::from));
    for folder in usual {
        if !folders.contains(&folder) {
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
    use std::sync::mpsc;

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

    /// Each of them can hide a program, also without a shell at all and with a registry that says nothing.
    #[test]
    fn only_an_answer_without_a_problem_is_complete() {
        let wrong = || std::io::Error::from(std::io::ErrorKind::TimedOut);
        for error in [
            ShellError::NoShell,
            ShellError::DidNotStart(wrong()),
            ShellError::TooSlow(Duration::ZERO),
            ShellError::NoAnswer(Ended::Code(3)),
            ShellError::Registry(wrong()),
        ] {
            let error = Arc::new(error);
            for problem in [
                EnvironmentProblem::NoAnswer(Arc::clone(&error)),
                EnvironmentProblem::StartFilesLeftOut(Arc::clone(&error)),
                EnvironmentProblem::StillTheEarlierAnswer(Arc::clone(&error)),
            ] {
                let origin = Origin {
                    source: Source::TheApp,
                    problem: Some(problem),
                };
                assert!(!origin.is_complete(), "{origin:?}");
            }
        }
        assert!(answer("", Source::LoginShell).origin.is_complete());
    }

    /// As with a shell on a disk that does not answer: even its start does not return.
    #[test]
    fn a_question_that_hangs_holds_nobody_up_and_can_still_answer() {
        const LONG: Duration = Duration::from_secs(60);
        let (go_on, gate) = mpsc::channel::<()>();
        let store = Arc::new(Store::asking());
        let asked = Arc::clone(&store);
        let (tell, told) = mpsc::channel();
        thread::spawn(move || {
            asked.ask_within(
                FIRST,
                Duration::from_millis(20),
                || answer("instead", Source::TheApp),
                move || {
                    gate.recv().expect("a test that goes on");
                    answer("late", Source::LoginShell)
                },
            );
            tell.send((asked.wait(), asked.wait_until_answered()))
        });
        let (first, second) = told.recv_timeout(LONG).expect("an answer in time");
        for now in [first, second] {
            assert_eq!(now.environment.get("PATH"), Some("instead".as_ref()));
            assert_eq!(now.origin.source, Source::TheApp);
        }
        // The next question would hang as well, so it does not start.
        assert_eq!(store.begin_again(), None);

        go_on.send(()).expect("a question that hangs");
        let (late, waited) = store
            .changed
            .wait_timeout_while(store.lock(), LONG, |state| {
                !matches!(
                    state,
                    State::Known {
                        question: Question::Answered,
                        ..
                    }
                )
            })
            .expect("no panic");
        assert!(!waited.timed_out());
        drop(late);
        let now = store.wait();
        assert_eq!(now.environment.get("PATH"), Some("late".as_ref()));
        assert_eq!(store.begin_again(), Some(FIRST + 1));
    }

    /// Whoever waited for one question can wake up when the next one is already open.
    #[test]
    fn the_time_of_a_question_does_not_end_the_next_one() {
        let store = Arc::new(Store::asking());
        store.answered(answer("first", Source::TheApp));
        let second = store.begin_again().expect("a second question");
        let (go_on, gate) = mpsc::channel::<()>();
        store.ask_within(
            FIRST,
            Duration::from_millis(20),
            || answer("instead", Source::TheApp),
            move || {
                gate.recv().expect("a test that goes on");
                answer("second", Source::LoginShell)
            },
        );
        assert!(store.lock().is_open(second));
        let now = store.wait();
        assert_eq!(now.environment.get("PATH"), Some("first".as_ref()));
        go_on.send(()).expect("a question that hangs");
        let now = store.wait_until_answered();
        assert_eq!(now.environment.get("PATH"), Some("second".as_ref()));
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
            assert!(store.begin_again().is_some());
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
