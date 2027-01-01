// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The process of the engine, from its start to its end, on threads of its own.

use std::io::{self, BufRead, BufReader, Read};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use semver::Version;
use wrensmith_link::app::{Door, Engine as Link, Expected, MeetError, Pulse, Stopper};
use wrensmith_process::{Folder, Input, Output, Program, Programs, Running, Start, StartError};
use wrensmith_project::trust::TrustEnded;
use wrensmith_project::{Folders, create_private_folder};

use super::problems::Problem;

/// The program of the engine, which lies beside that of the app.
const NAME: &str = "wrensmith_engine";

/// How long the engine may take to find the graphics card and join. The first time after an
/// update of the driver takes longest.
const JOINS: Duration = Duration::from_secs(60);

/// How long it may take to end by itself.
const ENDS: Duration = Duration::from_secs(3);

/// How long the system may take to end it after that.
const ENDED_BY_US: Duration = Duration::from_millis(500);

/// The longest line of the engine that the log takes.
const LONGEST_LINE: u64 = 1_000;

/// So many lines of one engine stand in the log, so that a flood never fills it.
const MOST_LINES: usize = 500;

/// Why no engine came.
#[derive(Debug, PartialEq)]
pub(crate) enum Why {
    /// The app can start nothing. A message says why.
    NoPrograms,
    /// The program of the engine is not beside that of the app.
    Missing,
    /// No graphics card can draw, and there is no driver that draws without one.
    NoGraphics,
    /// The graphics card or its driver failed each time, and the engine said how.
    Card(Problem),
    /// The engine comes from another version of the app.
    OtherVersion,
    /// The engine has another Bevy than the game.
    OtherBevy { needed: Version, found: Version },
    /// The engine cannot open the folder of the project.
    Project,
    /// The person does not trust the folder that is there now, or nobody can say which one it is.
    Trust(TrustEnded),
    /// The disk of the project does not say whether the folder is there.
    SilentDisk,
    /// It was started and said nothing for a whole minute. The next one would do the same.
    DidNotCome,
    /// The computer held up its start for too long.
    HeldUp,
    /// It ended before it was ready.
    Ended,
    /// The system does not let it work, in the words of the system.
    System(String),
}

impl Why {
    /// Notes in the log what kind of error it was. Its words can have the name of a person in a path.
    pub(super) fn project(error: &dyn std::error::Error) -> Self {
        let system = error.source().and_then(|source| source.downcast_ref());
        let kind = system.map(std::io::Error::kind);
        tracing::warn!(?kind, "the folder of the game cannot be used");
        Self::Project
    }

    /// Whether the next start can go better.
    pub(super) const fn can_pass(&self) -> bool {
        matches!(self, Self::Ended | Self::System(_))
    }
}

/// An engine that starts or runs. Dropping it ends the process.
#[derive(Debug)]
#[must_use = "dropping it ends the engine"]
pub(super) struct Process {
    shared: Arc<Shared>,
    joined: Receiver<Result<Link, Why>>,
}

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    must_end: bool,
    /// The error output is over, so the process is gone or about to go.
    is_silent: bool,
    /// Ends the wait for the engine.
    stopper: Option<Stopper>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.lock();
        change(&mut state);
        // Whoever it was, nobody comes any more.
        if (state.must_end || state.is_silent)
            && let Some(stopper) = state.stopper.take()
        {
            stopper.stop();
        }
        drop(state);
        self.changed.notify_all();
    }

    fn wait_for_the_end(&self) {
        let mut state = self.lock();
        while !state.must_end && !state.is_silent {
            let waited = self.changed.wait(state);
            state = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Process {
    /// Starts the engine. This waits for nothing, and everything that can go wrong comes from
    /// [`joined`](Self::joined).
    pub(super) fn start(programs: Arc<Programs>, folders: Folders, bevy: Version) -> Self {
        let shared = Arc::new(Shared::default());
        let (tells, joined) = async_channel::bounded(1);
        let told = tells.clone();
        let own = Arc::clone(&shared);
        let started = thread::Builder::new().name("engine".into()).spawn(move || {
            // Fails when nobody waits for it any more, and then the process ends below.
            if let Err(why) = run(&programs, &folders, bevy, &own, &tells) {
                drop(tells.send_blocking(Err(why)));
            }
        });
        if let Err(error) = started {
            drop(told.try_send(Err(Why::System(error.to_string()))));
        }
        Self { shared, joined }
    }

    /// Waits for the engine to join, or returns why it does not. The answer comes once.
    pub(super) fn joined(&self) -> impl Future<Output = Result<Link, Why>> + use<> {
        let joined = self.joined.clone();
        async move { joined.recv().await.unwrap_or(Err(Why::Ended)) }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.shared.change(|state| state.must_end = true);
    }
}

fn run(
    programs: &Programs,
    folders: &Folders,
    bevy: Version,
    shared: &Arc<Shared>,
    tells: &Sender<Result<Link, Why>>,
) -> Result<(), Why> {
    let system = |error: io::Error| Why::System(error.to_string());
    let door = Door::open(folders).map_err(system)?;
    shared.change(|state| state.stopper = Some(door.stopper()));
    // It goes to the folder of its own program by itself. Until then it stands in one of ours.
    create_private_folder(folders.data()).map_err(system)?;
    let folder = Folder::elsewhere(folders.data());
    let start = Start::new(
        Program::beside_the_app(NAME),
        folder.map_err(|error| Why::System(error.to_string()))?,
    )
    .input(Input::Open)
    .errors(Output::Direct);
    let mut running = programs.start(start).map_err(not_started)?;
    // From here on every way out ends the process, because dropping it does.
    if let Some(errors) = running.take_errors() {
        let shared = Arc::clone(shared);
        let listen = move || {
            keep_lines(errors);
            shared.change(|state| state.is_silent = true);
        };
        let named = thread::Builder::new().name("errors of the engine".into());
        named.spawn(listen).map_err(system)?;
    }
    if let Some(input) = running.take_input() {
        // An engine that ended already says so by that.
        if let Err(error) = door.invitation().give(input) {
            tracing::warn!(%error, "the engine takes no invitation");
        }
    }
    let app = env!("CARGO_PKG_VERSION");
    let expected = Expected {
        app: app.parse().unwrap_or(Version::new(0, 0, 0)),
        bevy,
        pulse: Pulse::default(),
    };
    let link = door.wait(&expected, JOINS).map_err(not_met)?;
    // Nobody waits for it when the window closed. Dropping it then says goodbye.
    drop(tells.send_blocking(Ok(link)));
    shared.wait_for_the_end();
    end(&mut running);
    Ok(())
}

/// Gives the engine time to end by itself, and then ends it.
fn end(running: &mut Running) {
    if running.wait(ENDS).is_some() {
        return;
    }
    tracing::warn!("the engine does not end by itself");
    if let Err(error) = running.end(ENDED_BY_US) {
        tracing::warn!(%error, "the engine is still running");
    }
}

/// Puts what the engine writes in our log. It writes no names and no content of the project.
///
/// Somebody has to read it all the time. The engine would stand still when it is full.
fn keep_lines(errors: impl Read) {
    let mut errors = BufReader::new(errors);
    let mut line = Vec::new();
    let mut count = 0_usize;
    loop {
        line.clear();
        let part = errors.by_ref().take(LONGEST_LINE);
        match read_line(part, &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        count = count.saturating_add(1);
        if count <= MOST_LINES {
            let line = String::from_utf8_lossy(&line);
            tracing::info!("engine: {}", line.trim());
        }
    }
}

fn read_line(mut from: impl BufRead, line: &mut Vec<u8>) -> io::Result<usize> {
    from.read_until(b'\n', line)
}

fn not_started(error: StartError) -> Why {
    match error {
        StartError::Find(_) => Why::Missing,
        StartError::AppMoved | StartError::NotAsked | StartError::Closing => Why::NoPrograms,
        StartError::NoAnswer(_) => Why::HeldUp,
        error => Why::System(error.to_string()),
    }
}

fn not_met(error: MeetError) -> Why {
    match error {
        MeetError::EngineTooOld { engine } | MeetError::EngineTooNew { engine } => {
            tracing::error!(%engine, "the engine comes from another version");
            Why::OtherVersion
        }
        MeetError::OtherBevy { expected, found } => Why::OtherBevy {
            needed: expected,
            found,
        },
        MeetError::Connection(error) => Why::System(error.to_string()),
        MeetError::TimedOut => Why::DidNotCome,
        _ => Why::Ended,
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::app::MeetError;

    use super::{Why, not_met};

    /// Each try with a silent engine takes a minute, and the person would wait for five of them.
    #[test]
    fn a_silent_engine_is_told_at_once_and_one_that_ended_starts_again() {
        let silent = not_met(MeetError::TimedOut);
        assert!(matches!(silent, Why::DidNotCome) && !silent.can_pass());
        let ended = not_met(MeetError::Stopped);
        assert!(matches!(ended, Why::Ended) && ended.can_pass());
    }
}
