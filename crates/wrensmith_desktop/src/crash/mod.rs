// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A file on this computer when our own code panics.
//!
//! The file has the version, the system, the place in the code and the way there. It leaves
//! out the text of the panic, because that can hold content of the user: a failed
//! `unwrap` prints the value of the error. A crash outside our code, such as in a graphics
//! driver, gives no file. [`crate::run::Run::earlier_bad_ends`] finds that one.

mod report;

use std::backtrace::Backtrace;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{self, Write as _};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use wrensmith_project::{Build, Folders, create_private_folder};

use crate::home::HomeHider;
use crate::logs::LogFlusher;
use crate::run::{RunId, report_name};
use crate::{About, Clock};
use report::Details;

/// A part of the app that panics again and again does not fill the disk.
const MOST_REPORTS: u32 = 10;

/// How long a panic waits for the last lines of the log.
const LAST_LINES: Duration = Duration::from_millis(500);

/// Hears about a panic, with the report when there is one.
type Listener = Box<dyn Fn(Option<&Path>) + Send + Sync>;

/// Writes a report for each panic of this run.
pub struct CrashReports {
    folder: PathBuf,
    run: RunId,
    about: About,
    hider: HomeHider,
    clock: Clock,
    logs: Option<LogFlusher>,
    listener: Option<Listener>,
    written: AtomicU32,
}

impl fmt::Debug for CrashReports {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CrashReports")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

impl CrashReports {
    /// Prepares the reports of a run. They go to the folder of the logs.
    #[must_use]
    pub fn new(folders: &Folders, run: &RunId, about: About, clock: Clock) -> Self {
        Self {
            folder: folders.logs().to_owned(),
            run: run.clone(),
            about,
            hider: HomeHider::new(folders),
            clock,
            logs: None,
            listener: None,
            written: AtomicU32::new(0),
        }
    }

    /// Also writes the last lines of the log when something panics.
    #[must_use]
    pub fn with_logs(self, logs: LogFlusher) -> Self {
        Self {
            logs: Some(logs),
            ..self
        }
    }

    /// Also tells about each panic, because the app goes on when only a thread stops.
    ///
    /// The listener runs in the thread that panics, so it may not wait or panic itself.
    #[must_use]
    pub fn with_listener(self, listener: impl Fn(Option<&Path>) + Send + Sync + 'static) -> Self {
        Self {
            listener: Some(Box::new(listener)),
            ..self
        }
    }

    /// Writes a report for every panic from now on, in every thread.
    ///
    /// A development build also prints the panic as Rust always does. A release prints only
    /// where the report is, because the output of an app often ends up in a system log.
    pub fn install(self) {
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |panic| {
            let report = self.write(panic).ok().flatten();
            if let Some(logs) = &self.logs {
                logs.flush(LAST_LINES);
            }
            if let Some(listener) = &self.listener {
                listener(report.as_deref());
            }
            match self.about.build {
                Build::Development => before(panic),
                Build::Release => tell(report),
            }
        }));
    }

    /// Writes one report, or nothing when there are enough. Nothing here may panic or wait
    /// for a lock.
    fn write(&self, panic: &PanicHookInfo<'_>) -> io::Result<Option<PathBuf>> {
        let number = self.written.fetch_add(1, Ordering::Relaxed);
        if number >= MOST_REPORTS {
            return Ok(None);
        }
        let backtrace = Backtrace::force_capture();
        let place = panic.location().map(ToString::to_string);
        let current = thread::current();
        let details = Details {
            about: &self.about,
            run: &self.run,
            time: (self.clock)(),
            thread: current.name(),
            place: place.as_deref(),
            backtrace: &backtrace,
        };
        let text = self.hider.hide(&details.to_string());
        create_private_folder(&self.folder)?;
        let name = report_name(&self.run, number.saturating_add(1));
        let path = self.folder.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path)?;
        file.write_all(text.as_bytes())?;
        // NOTE: our own design; the report is there, and a disk that cannot flush is no reason
        // to say that it is not.
        drop(file.sync_all());
        Ok(Some(path))
    }
}

fn tell(report: Option<PathBuf>) {
    let mut output = io::stderr().lock();
    // NOTE: our own design; there may be nobody to read the output, and nothing else to tell.
    drop(match report {
        Some(path) => writeln!(
            output,
            "Wrensmith has a problem. Report: {}",
            path.display()
        ),
        None => writeln!(output, "Wrensmith has a problem."),
    });
}
