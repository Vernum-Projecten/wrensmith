// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Log files with a size limit, in the logs folder.
//!
//! Events of our own crates are written. Of a library only an error is, with its place and without its words,
//! because those may be contents. The page of this crate says what our own code may never log.

mod events;
mod files;
mod libraries;
#[cfg(test)]
mod tests;
mod worker;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use std::time::{Duration, SystemTime};

use tracing::{Level, Subscriber};
use wrensmith_project::{Build, Folders};

use crate::home::HomeHider;
use crate::run::RunId;
use crate::{About, Clock};
use files::LogFiles;
use worker::{Message, Shared};

/// How long the end of the app waits for the last lines.
const LAST_LINES: Duration = Duration::from_secs(1);

/// How much is written.
#[derive(Clone, Copy, Debug)]
pub struct LogOptions {
    /// The least important level that is written.
    pub level: Level,
    /// The most bytes in one file.
    pub largest_file: u64,
    /// The most bytes of all logs and crash reports together. The oldest go first.
    pub largest_total: u64,
    /// The clock for the time of each line.
    pub clock: Clock,
}

impl LogOptions {
    /// Returns the usual limits: 5 MiB for one file and 50 MiB together.
    #[must_use]
    pub fn new(build: Build) -> Self {
        Self {
            level: match build {
                Build::Release => Level::INFO,
                Build::Development => Level::DEBUG,
            },
            largest_file: 5 * 1024 * 1024,
            largest_total: 50 * 1024 * 1024,
            clock: SystemTime::now,
        }
    }
}

/// Why lines do not reach the disk now. Writing is tried again with each new line.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the log cannot be written: {0}")]
pub struct LogProblem(pub io::ErrorKind);

/// The logs of this run. Keep it until the app ends, because dropping it writes the last
/// lines.
#[derive(Debug)]
pub struct Logs {
    folder: PathBuf,
    flusher: LogFlusher,
    shared: Arc<Shared>,
}

impl Logs {
    /// Starts to write logs, and returns what collects the events.
    ///
    /// Give the second value to [`tracing::subscriber::set_global_default`] in the app, and
    /// to [`tracing::subscriber::with_default`] in a test. This never fails: when the folder
    /// cannot be written, the app runs without logs and [`Logs::problem`] says why. Writing
    /// happens on a thread of its own, so a slow disk never holds up the app.
    #[must_use]
    pub fn open(
        folders: &Folders,
        run: &RunId,
        about: &About,
        options: LogOptions,
    ) -> (Self, impl Subscriber + Send + Sync + use<>) {
        let files = LogFiles::new(
            folders.logs().to_owned(),
            run.clone(),
            format!("{} on {}\n", about.program(), about.system),
            &options,
        );
        let shared = Arc::new(Shared::default());
        let sender = worker::start(files, &shared);
        let logs = Self {
            folder: folders.logs().to_owned(),
            flusher: LogFlusher(sender.clone()),
            shared: Arc::clone(&shared),
        };
        let hider = HomeHider::new(folders);
        let lines = worker::Lines::new(sender, shared, hider);
        (logs, events::collect(lines, &options))
    }

    /// Lets this process hear errors of libraries that use the `log` crate.
    ///
    /// It is for the whole process, so a test leaves it out.
    pub fn hear_libraries() {
        libraries::hear();
    }

    /// Returns the folder with the logs, to show it to the user.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Returns why the last line was not written, or nothing when it was.
    #[must_use]
    pub fn problem(&self) -> Option<LogProblem> {
        self.shared.problem()
    }

    /// Waits for the lines so far, at most for `limit`, and says whether the last one is in a
    /// file. Only then can the app tell the user about a log.
    #[must_use]
    pub fn is_saved(&self, limit: Duration) -> bool {
        self.flusher.flush(limit);
        self.shared.has_lines() && self.problem().is_none()
    }

    /// Returns a handle that a crash uses to write the last lines.
    #[must_use]
    pub fn flusher(&self) -> LogFlusher {
        self.flusher.clone()
    }
}

impl Drop for Logs {
    fn drop(&mut self) {
        self.flusher.flush(LAST_LINES);
    }
}

/// Waits until the lines so far are written.
#[derive(Clone)]
pub struct LogFlusher(SyncSender<Message>);

impl LogFlusher {
    /// Waits for the lines so far, at most for `limit`.
    pub fn flush(&self, limit: Duration) {
        worker::flush(&self.0, limit);
    }
}

impl fmt::Debug for LogFlusher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LogFlusher")
    }
}
