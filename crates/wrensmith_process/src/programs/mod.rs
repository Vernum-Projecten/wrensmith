// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every program that the app started, from the start to the end.
//!
//! - `chosen`: programs that the user chose a file for
//! - `list`: what runs now
//! - `notebook`: tells the guard and a file about it, on macOS and Linux
//! - `courier`: brings that there without making anyone wait
//! - `running`: one program, for the part of the app that started it
//! - `terminal`: a program in a terminal
//! - `batch`: arguments for a batch file of Windows
//! - `git`: tells Git which repository it works in
//! - `error`: why something did not start

mod batch;
mod chosen;
#[cfg(unix)]
mod courier;
mod error;
mod git;
mod list;
#[cfg(unix)]
mod notebook;
mod running;
mod terminal;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

#[cfg(windows)]
pub(crate) use batch::batch_line;
use chosen::Chosen;
pub use error::StartError;
use list::List;
pub use list::Protection;
pub use running::Running;
#[cfg(unix)]
pub(crate) use running::end_in_the_background;

use crate::environment::{Answer, Environment, FIRST, Origin, Store};
use crate::find::{self, FindError, FoundProgram};
use crate::launch::{Blueprint, EndError, GoesOn, Refused};
use crate::records::Leftovers;
use crate::request::{Program, RequestError, Start, UserChoice, is_git};
use wrensmith_project::trust::TrustedProject;

/// How long a shell that took too long may take to end.
const ENDING_THE_SHELL: Duration = Duration::from_secs(1);

/// How often to look whether somebody still waits for a start.
const LOOK: Duration = Duration::from_millis(50);

/// Says what [`Programs`] needs to know about the app.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The environment that the app was started with, from [`Environment::of_the_app`].
    pub environment: Environment,
    /// The program file of the app, from [`std::env::current_exe`].
    ///
    /// It is started a second time as the [`guard`](crate::guard) and for every start on macOS and Linux.
    /// Its `main` has to begin with
    /// [`stand_when_asked`](crate::guard::stand_when_asked).
    pub app: PathBuf,
    /// A folder of the app for the list of what runs. It is made when it is needed.
    pub records: PathBuf,
    /// How long the login shell may take to tell its environment, both tries together.
    ///
    /// Programs wait at most a second longer for it, also when the shell does not even start.
    /// Then they get the environment of the app. An answer that comes later still counts.
    pub shell_limit: Duration,
    /// How long the app may take to become a program, on macOS and Linux.
    ///
    /// Every start gets all of it, because a computer that stood still can be slow for longer. Show that
    /// the app waits, and let the person stop it with [`Programs::start_while`].
    pub start_limit: Duration,
    /// Whether to ask the system for the present environment of the user: the login shell, or the
    /// registry on Windows. Without it, programs get [`Setup::environment`] as it is.
    pub asks_the_system: bool,
}

impl Setup {
    /// Asks the system, with the usual limits: 15 seconds for the shell, and 30 for the app.
    #[must_use]
    pub fn new(environment: Environment, app: PathBuf, records: PathBuf) -> Self {
        Self {
            environment,
            app,
            records,
            shell_limit: Duration::from_secs(15),
            start_limit: crate::launch::START_LIMIT,
            asks_the_system: true,
        }
    }
}

/// Starts every other program, and ends them all with the app.
///
/// The app has one of these. Dropping it ends every program at once, without asking.
/// Use [`Programs::end_all`] to ask them first.
///
/// The interface may call these at any moment, also while it draws, because they wait for
/// nothing: [`Programs::protection`], [`Programs::environment`], [`Programs::refresh`],
/// [`Programs::take_leftovers`], [`Programs::choose`] and [`Programs::chosen_place`]. Every other method can wait for the shell, the disk, the guard
/// or a program, and so does dropping this. Those belong in a background task.
#[derive(Debug)]
pub struct Programs {
    inner: Arc<Inner>,
    leftovers: Leftovers,
}

#[derive(Debug)]
struct Inner {
    setup: Setup,
    store: Arc<Store>,
    list: Arc<List>,
    chosen: Chosen,
}

impl Programs {
    /// Gets ready to start programs, and asks for the environment of the user in the background.
    ///
    /// It also looks for programs that an earlier run left behind, so call it outside the
    /// interface thread.
    ///
    /// # Errors
    ///
    /// Returns [`StartError::System`] when the system gives no thread for the question, and
    /// [`StartError::NotAsked`] when `main` does not begin with
    /// [`stand_when_asked`](crate::guard::stand_when_asked).
    pub fn open(setup: Setup) -> Result<Self, StartError> {
        if crate::guard::is_asked(std::env::args_os()) {
            return Err(StartError::NotAsked);
        }
        #[cfg(unix)]
        let leftovers = crate::records::leftovers(&setup.records);
        #[cfg(windows)]
        let leftovers = Leftovers::default();
        let inner = Arc::new(Inner {
            list: List::open(&setup).map_err(StartError::System)?,
            setup,
            store: Arc::new(Store::asking()),
            chosen: Chosen::default(),
        });
        if inner.setup.asks_the_system {
            Inner::ask_in_the_background(&inner, FIRST)?;
        } else {
            let environment = inner.setup.environment.clone();
            inner.store.answered(Answer::as_it_is(environment));
        }
        Ok(Self { inner, leftovers })
    }

    /// Returns what an earlier run of the app left running, and takes it out of this value.
    ///
    /// Nothing ends these programs by itself. Show them to the user.
    pub fn take_leftovers(&mut self) -> Leftovers {
        std::mem::take(&mut self.leftovers)
    }

    /// Says where the environment comes from and what went wrong, or `None` while the first
    /// question is open.
    #[must_use]
    pub fn environment(&self) -> Option<Origin> {
        self.inner.store.known().map(|answer| answer.origin.clone())
    }

    /// Says what ends the programs when the app is killed. It never waits.
    #[must_use]
    pub fn protection(&self) -> Protection {
        self.inner.list.protection()
    }

    /// Asks for the environment again, in the background.
    ///
    /// Programs that start in the meantime get the last one. When the new question fails, the last
    /// good answer stays and [`Programs::environment`] says so. While an earlier question hangs,
    /// for example on a disk that does not answer, no new one starts. Call this when the user installed
    /// something: from a button such as "Look again", and when the window of the app comes to
    /// the front while a program is missing.
    ///
    /// # Errors
    ///
    /// Returns [`StartError::System`] when the system gives no thread for the question.
    pub fn refresh(&self) -> Result<(), StartError> {
        if !self.inner.setup.asks_the_system {
            return Ok(());
        }
        if let Some(number) = self.inner.store.begin_again() {
            let last = self.inner.store.known();
            if let Err(error) = Inner::ask_in_the_background(&self.inner, number) {
                // The question is not open any more, so the last answer counts again.
                if let Some(last) = last {
                    self.inner.store.answered(Answer::clone(&last));
                }
                return Err(error);
            }
        }
        Ok(())
    }

    /// Waits for the question that is open now, at most a second longer than
    /// [`Setup::shell_limit`], and says where the environment comes from.
    #[must_use]
    pub fn wait_for_environment(&self) -> Origin {
        self.inner.store.wait_until_answered().origin.clone()
    }

    /// Takes the file that the user chose for a program, such as `git`, or nothing for the one in `PATH`.
    ///
    /// It counts from the next start on. When the file is not there, nothing else is started in its
    /// place. The folder of a chosen `cargo` stands first in the `PATH` of Cargo, so that it finds the
    /// `rustc` beside it.
    ///
    /// # Errors
    ///
    /// Returns [`RequestError::NotAbsolute`] when the path is not a full one. The last choice stays then.
    pub fn choose(
        &self,
        name: &'static str,
        place: Option<UserChoice<PathBuf>>,
    ) -> Result<(), RequestError> {
        self.inner.chosen.choose(name, place)
    }

    /// Returns the file that the user chose for a program, whether it is there or not.
    #[must_use]
    pub fn chosen_place(&self, program: &Program) -> Option<PathBuf> {
        self.inner.chosen.place(program)
    }

    /// Finds a program without starting it. It waits for the first environment.
    ///
    /// `project` is the folder where nothing is taken from.
    ///
    /// # Errors
    ///
    /// Returns a [`FindError`] when there is no such program.
    pub fn find(
        &self,
        program: &Program,
        project: Option<&std::path::Path>,
    ) -> Result<FoundProgram, FindError> {
        self.inner.find(program, project)
    }

    /// Starts a program. This waits for the first environment, so call it in the background.
    ///
    /// # Errors
    ///
    /// Returns a [`StartError`] that says what was wrong. Nothing runs then.
    pub fn start(&self, start: Start) -> Result<Running, StartError> {
        self.inner.start(start, &|| true)
    }

    /// Does the same, and gives up as soon as `goes_on` says no.
    ///
    /// `goes_on` is called on this thread, many times in a second, until the program runs. A start usually
    /// takes some milliseconds. It can take much longer on a computer that stands still, or while a guard
    /// against malware looks at a new program.
    ///
    /// # Errors
    ///
    /// Returns [`StartError::Stopped`] then. On macOS and Linux the program never runs when it was stopped before
    /// it got its order. In every other case it is ended at once.
    pub fn start_while(
        &self,
        start: Start,
        goes_on: &dyn Fn() -> bool,
    ) -> Result<Running, StartError> {
        if !goes_on() {
            return Err(StartError::Stopped);
        }
        // With no place in the channel, a program comes only to somebody who still waits for it.
        let (gives, takes) = mpsc::sync_channel(0);
        let is_wanted = Arc::new(AtomicBool::new(true));
        let wanted = Arc::clone(&is_wanted);
        let inner = Arc::clone(&self.inner);
        thread::Builder::new()
            .name("start".into())
            .spawn(move || {
                if let Err(mpsc::SendError(Ok(late))) =
                    gives.send(inner.start(start, &|| wanted.load(Ordering::Acquire)))
                {
                    // Whoever wanted it is gone.
                    let mut late: Running = late;
                    if let Err(error) = late.end(Duration::ZERO) {
                        tracing::warn!(%error, "a program that came too late still runs");
                    }
                }
            })
            .map_err(StartError::System)?;
        loop {
            match takes.recv_timeout(LOOK) {
                Ok(started) => return started,
                Err(mpsc::RecvTimeoutError::Timeout) if goes_on() => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    is_wanted.store(false, Ordering::Release);
                    return Err(StartError::Stopped);
                }
                Err(gone @ mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(StartError::System(std::io::Error::other(gone)));
                }
            }
        }
    }

    /// Starts `git init` for a project that lies in no repository. The output is kept.
    ///
    /// There are no settings or hooks of Git yet, so this is the one command that needs no proof for
    /// Git. It takes no arguments, because one could bring hooks along. Check first that no folder
    /// above the project has a repository.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Programs::start`].
    pub fn make_repository(&self, project: &TrustedProject) -> Result<Running, StartError> {
        self.start(Start::new_repository(project))
    }

    /// Ends every program: it asks first, and after `limit` the system ends what is left.
    ///
    /// Nothing can start any more after this.
    ///
    /// # Errors
    ///
    /// Returns the first [`EndError`]. The other programs are ended all the same.
    pub fn end_all(&self, limit: Duration) -> Result<(), EndError> {
        self.inner.list.end_all(limit)
    }
}

/// Says why the system did not start a program.
fn did_not_start(blueprint: &Blueprint, error: std::io::Error) -> StartError {
    let error = match error.downcast::<Refused>() {
        Ok(Refused(error)) if !can_pass(&error) => {
            return StartError::DidNotStart {
                program: blueprint.program.clone(),
                error,
            };
        }
        Ok(Refused(error)) | Err(error) => error,
    };
    if can_pass(&error) {
        tracing::warn!(%error, "the computer has no room for a program now");
        return StartError::NoAnswer(blueprint.program.clone());
    }
    #[cfg(unix)]
    if error.get_ref().and_then(|error| error.downcast_ref())
        == Some(&crate::launch::AppProblem::Moved)
    {
        return StartError::AppMoved;
    }
    #[cfg(unix)]
    if error.get_ref().and_then(|error| error.downcast_ref())
        == Some(&crate::launch::AppProblem::Silent)
    {
        return StartError::NoAnswer(blueprint.program.clone());
    }
    if error.kind() == std::io::ErrorKind::InvalidInput {
        StartError::Argument
    } else {
        StartError::CouldNotStart {
            program: blueprint.program.clone(),
            error,
        }
    }
}

/// Says whether the same start can work a moment later. The computer is full, or somebody holds or writes the file.
///
/// <https://man7.org/linux/man-pages/man2/execve.2.html>
/// <https://man7.org/linux/man-pages/man2/fork.2.html>
/// <https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes>
fn can_pass(error: &std::io::Error) -> bool {
    // NOTE: `EAGAIN`, `ENOMEM`, `ENFILE`, `EMFILE` and `ETXTBSY`. On Windows `ERROR_TOO_MANY_OPEN_FILES`,
    // `ERROR_NOT_ENOUGH_MEMORY`, `ERROR_SHARING_VIOLATION`, `ERROR_NO_SYSTEM_RESOURCES` and
    // `ERROR_COMMITMENT_LIMIT`.
    const FOR_NOW: [i32; 5] = if cfg!(windows) {
        [4, 8, 32, 1450, 1455]
    } else if cfg!(target_os = "macos") {
        [35, 12, 23, 24, 26]
    } else {
        [11, 12, 23, 24, 26]
    };
    error
        .raw_os_error()
        .is_some_and(|number| FOR_NOW.contains(&number))
}

impl Drop for Programs {
    fn drop(&mut self) {
        if let Err(error) = self.end_all(Duration::ZERO) {
            tracing::warn!(%error, "a program is still running while the app ends");
        }
    }
}

impl Inner {
    fn find(
        &self,
        program: &Program,
        project: Option<&std::path::Path>,
    ) -> Result<FoundProgram, FindError> {
        let mut environment = self.store.wait().environment.clone();
        if let Some(place) = self.chosen.place(program) {
            return find::chosen(&place, &environment);
        }
        self.chosen.go_first(program, &mut environment);
        find::find(
            program.which(),
            &environment,
            &self.list.app().place(),
            project,
        )
    }

    fn start(&self, start: Start, goes_on: GoesOn<'_>) -> Result<Running, StartError> {
        let (name, _, blueprint) = self.prepare(start)?;
        let started = self.list.launch(&name, &blueprint, goes_on);
        let started = started.map_err(|error| {
            if goes_on() {
                did_not_start(&blueprint, error)
            } else {
                StartError::Stopped
            }
        })?;
        started.map(Running::new).ok_or(StartError::Closing)
    }

    /// Turns a wish into exactly what the system has to do.
    /// It returns the name of the program, whether it is a batch file, and the rest.
    fn prepare(&self, start: Start) -> Result<(String, bool, Blueprint), StartError> {
        let folder = start.folder.path().to_path_buf();
        if !folder.is_dir() {
            return Err(StartError::NoFolder(folder));
        }
        let found = self.find(&start.program, start.folder.project_root())?;
        let mut environment = self.store.wait().environment.clone();
        self.chosen.go_first(&start.program, &mut environment);
        if found.is_batch() {
            // `cmd.exe` looks in the current folder first, which can be the project.
            // https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-needcurrentdirectoryforexepathw
            environment.set("NoDefaultCurrentDirectoryInExePath", "1");
        }
        // This comes after everything that can wait, because the settings of Git can change until the
        // program starts.
        let runs_git = start.program.is_git() || is_git(found.path());
        git::point_to(
            &start.folder.check_git(runs_git)?,
            &mut environment,
            &start.folder,
        );
        for (name, value) in start.environment {
            match value {
                Some(value) => environment.set(name, value.as_os_str()),
                None => environment.remove(name),
            }
        }
        let arguments: Vec<OsString> = start
            .arguments
            .iter()
            .map(|word| word.as_os_str().to_os_string())
            .collect();
        if found.is_batch() {
            batch::check(found.path(), &arguments)?;
        }
        let name = found
            .path()
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned());
        Ok((
            name,
            found.is_batch(),
            Blueprint {
                program: found.path().into(),
                arguments,
                environment,
                folder,
                input: start.input,
                output: start.output,
                errors: start.errors,
            },
        ))
    }

    fn ask_in_the_background(inner: &Arc<Self>, number: u64) -> Result<(), StartError> {
        let inner = Arc::clone(inner);
        thread::Builder::new()
            .name("environment".into())
            .spawn(move || {
                let limit = inner.setup.shell_limit;
                let asks = Arc::clone(&inner);
                inner.store.ask_within(
                    number,
                    limit.saturating_add(ENDING_THE_SHELL),
                    || crate::environment::too_late(&inner.setup.environment, limit),
                    move || asks.ask(),
                );
            })
            .map(drop)
            .map_err(StartError::System)
    }

    #[cfg(unix)]
    fn ask(&self) -> Answer {
        crate::environment::ask(&self.setup.environment, self.setup.shell_limit, &|shell| {
            self.list
                .launch("login shell", shell, &|| true)?
                .ok_or_else(|| std::io::Error::other("the app is closing"))
        })
    }

    #[cfg(windows)]
    fn ask(&self) -> Answer {
        crate::environment::ask(&self.setup.environment)
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;

    use super::{did_not_start, error::StartError};
    use crate::environment::Environment;
    use crate::launch::{Blueprint, Refused};
    use crate::{Input, Output};

    /// Each of these says that the computer is full for a moment, or that somebody holds the file.
    #[test]
    fn a_computer_that_is_full_for_a_moment_is_no_broken_tool() {
        #[cfg(windows)]
        let (passes, stays) = ([4, 8, 32, 1450, 1455], [2, 5, 193, 740]);
        #[cfg(unix)]
        let (passes, stays) = {
            use rustix::io::Errno;
            let number = Errno::raw_os_error;
            (
                [
                    Errno::AGAIN,
                    Errno::NOMEM,
                    Errno::NFILE,
                    Errno::MFILE,
                    Errno::TXTBSY,
                ]
                .map(number),
                [Errno::NOENT, Errno::ACCESS, Errno::NOEXEC, Errno::PERM].map(number),
            )
        };
        let blueprint = Blueprint {
            program: PathBuf::from("tool"),
            arguments: Vec::new(),
            environment: Environment::default(),
            folder: PathBuf::new(),
            input: Input::Nothing,
            output: Output::Ignore,
            errors: Output::Ignore,
        };
        // The system refuses the program itself, or something around it.
        let both = |number| {
            let refused = Refused(io::Error::from_raw_os_error(number));
            [
                io::Error::other(refused),
                io::Error::from_raw_os_error(number),
            ]
            .map(|error| did_not_start(&blueprint, error))
        };
        for number in passes {
            for told in both(number) {
                assert!(matches!(told, StartError::NoAnswer(_)), "{number}: {told}");
            }
        }
        for number in stays {
            for told in both(number) {
                assert!(!matches!(told, StartError::NoAnswer(_)), "{number}: {told}");
            }
        }
    }
}
