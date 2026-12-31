// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One build of a game with the user's own Cargo (FST-3).
//!
//! Cargo writes its messages as JSON to its output, and how far it is to its error output. The
//! first is a promise, see <https://doc.rust-lang.org/cargo/reference/external-tools.html>. The
//! second is text for people, so a line that this code does not understand changes nothing, and
//! the number of parts is then unknown.
//!
//! - `run`: starts Cargo, waits for it and stops it
//! - `shared`: what the threads tell the owner of a build, within limits
//! - `lines`: reads lines of a limited length
//! - `progress`: the error output
//! - `messages`: the JSON
//! - `failure`: why a build failed

pub(crate) mod failure;
pub(crate) mod lines;
mod messages;
mod progress;
mod run;
mod shared;

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use wrensmith_process::{Programs, StartError};
use wrensmith_project::Foreign;
use wrensmith_project::look::Game;
use wrensmith_project::trust::{TrustEnded, TrustedProject};

pub(crate) use run::may_start;

pub use failure::Failure;
pub use messages::{BuildMessage, Place, Weight};
pub use progress::{Phase, Progress};
use shared::Shared;

/// A build that runs. Dropping it stops the build.
///
/// ```no_run
/// use std::{sync::Arc, time::Duration};
/// use wrensmith_build::{Build, BuildEvent, Outcome};
/// # use wrensmith_project::{look::Game, trust::TrustedProject};
///
/// # fn first_build(
/// #     programs: &Arc<wrensmith_process::Programs>,
/// #     project: &TrustedProject,
/// #     game: &Game,
/// # ) -> std::io::Result<Outcome> {
/// let build = Build::start(programs, project, game)?;
/// loop {
///     // In a background task. A button in the window calls `build.stop()`.
///     match build.wait(Duration::from_secs(1)) {
///         None => {}
///         Some(BuildEvent::Progress(progress)) => drop(progress),
///         Some(BuildEvent::Message(message)) => drop(message),
///         Some(BuildEvent::Finished(outcome)) => return Ok(outcome),
///     }
/// }
/// # }
/// ```
#[derive(Debug)]
#[must_use = "dropping it stops the build"]
pub struct Build {
    shared: Arc<Shared>,
}

/// What happened in a build.
#[derive(Debug)]
pub enum BuildEvent {
    /// The build came further. Only the newest one is kept.
    Progress(Progress),
    /// The compiler reports a mistake or a warning.
    Message(BuildMessage),
    /// The build is over. This comes last, and once.
    Finished(Outcome),
}

/// How a build ended.
#[derive(Debug)]
pub enum Outcome {
    /// The game is built.
    Succeeded {
        /// The program of the game. Several programs give the one that `cargo run` starts, and
        /// nothing when the project does not say which that is.
        program: Option<PathBuf>,
    },
    /// Somebody stopped it. What is finished stays, so the next build goes on from there.
    Stopped,
    /// Cargo ended with a mistake.
    Failed(Failure),
    /// It ended well, and Cargo itself never said how the build went. The program can be another one
    /// than Cargo, or a very busy computer kept its last line back.
    Unheard,
    /// Cargo did not run at all.
    NotStarted(NotStarted),
}

/// Why a build did not start.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NotStarted {
    /// The answer of the user does not hold any more, so ask again.
    #[error(transparent)]
    TrustEnded(#[from] TrustEnded),
    /// The folder of the project is not there any more, or cannot be reached.
    #[error("the folder of the project is gone")]
    FolderGone,
    /// The game lies in another project than the trusted one.
    #[error("the game does not belong to the trusted project")]
    OtherProject,
    /// Cargo is missing or did not start.
    #[error(transparent)]
    Cargo(#[from] StartError),
    /// The system has no thread left.
    #[error("the system cannot do more work in the background")]
    System(#[source] io::Error),
}

impl Build {
    /// Starts to build a game of a trusted project. This waits for nothing.
    ///
    /// Everything that can go wrong comes as an [`Outcome`].
    ///
    /// # Errors
    ///
    /// Returns an error when the system gives no thread.
    pub fn start(
        programs: &Arc<Programs>,
        project: &TrustedProject,
        game: &Game,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared::default());
        run::in_the_background(programs, project, game, &shared)?;
        Ok(Self { shared })
    }

    /// Waits for the next event, and returns nothing when the time is up or all is told.
    ///
    /// Messages come before the progress, and the end comes last.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> Option<BuildEvent> {
        self.shared.wait(limit)
    }

    /// Returns how far the build is. It never waits, so a view may call it while it draws.
    #[must_use]
    pub fn progress(&self) -> Progress {
        self.shared.progress()
    }

    /// Returns the last part of what Cargo said in words, for the details. It never waits.
    ///
    /// It can hold paths of the user, so never log it. Show it with [`Foreign::with_its_lines`].
    #[must_use]
    pub fn details(&self) -> Foreign<String> {
        self.shared.details().into()
    }

    /// Returns how many messages were thrown away because nobody took them in time.
    #[must_use]
    pub fn lost_messages(&self) -> u64 {
        self.shared.lost_messages()
    }

    /// Asks the build to stop. It never waits, and [`Outcome::Stopped`] says that it is done.
    pub fn stop(&self) {
        self.shared.ask_to_stop();
    }
}

impl Drop for Build {
    fn drop(&mut self) {
        self.stop();
    }
}
