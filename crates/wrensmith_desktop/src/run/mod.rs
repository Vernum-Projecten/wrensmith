// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which runs of the app there were, and which of them ended badly.
//!
//! Each run has a marker file that it keeps locked. The system takes the lock away when the
//! process ends, in whatever way. So a marker without a lock is a run that ended without
//! calling [`Run::end`]: a crash, a crash in a graphics driver, a kill or a power cut. A
//! marker with a lock belongs to an app that runs now.

mod files;
mod id;

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use wrensmith_project::{Folders, create_private_folder};

pub(crate) use files::{files_of_runs, log_name, report_name};
pub use id::RunId;

/// The end of the name of a marker.
const RUNNING: &str = "running";

/// The end of the name of a marker that a run left on purpose: it came to its end, and a part
/// of it had stopped before.
const PROBLEM: &str = "problem";

/// The end of the name of a marker that has no lock yet.
const STARTING: &str = "starting";

/// Older than this, a marker without a lock comes from an app that died at its first step.
const LEFT_BEHIND: Duration = Duration::from_hours(1);

/// The marker of this run could not be made, so a crash of it will go unnoticed.
#[derive(Debug, thiserror::Error)]
#[error("the marker {} cannot be made", .path.display())]
pub struct RunError {
    /// The marker file.
    pub path: PathBuf,
    /// What the system answered.
    #[source]
    pub source: io::Error,
}

/// This run of the app. Keep it until the process ends.
#[derive(Debug)]
pub struct Run {
    id: RunId,
    marker: PathBuf,
    logs: PathBuf,
    failed: AtomicBool,
    /// Holds the lock.
    _file: File,
}

impl Run {
    /// Marks that this run began.
    ///
    /// # Errors
    ///
    /// Returns an error when the marker cannot be written or locked. The app can go on.
    pub fn begin(folders: &Folders, id: RunId) -> Result<Self, RunError> {
        let folder = folders.data().join("runs");
        let marker = folder.join(format!("{id}.{RUNNING}"));
        let file = lock_marker(&folder, &id, &marker).map_err(|source| RunError {
            path: marker.clone(),
            source,
        })?;
        Ok(Self {
            id,
            marker,
            logs: folders.logs().to_owned(),
            failed: AtomicBool::new(false),
            _file: file,
        })
    }

    /// Returns the id, which is also in the names of the logs and reports.
    #[must_use]
    pub const fn id(&self) -> &RunId {
        &self.id
    }

    /// Notes that this run failed. Whatever ends it now, the next start finds a [`BadEnd`].
    pub fn fail(&self) {
        self.failed.store(true, Ordering::Release);
    }

    /// Notes that this run ends well, unless it [failed](Run::fail).
    ///
    /// Call it as the last step, from every place where the app or the system ends the
    /// process in an orderly way. On macOS nothing after `quit` runs, so call it before.
    ///
    /// # Errors
    ///
    /// Returns an error when the marker cannot be removed. The next start then takes this
    /// run for a crash.
    pub fn end(&self) -> io::Result<()> {
        if self.failed.load(Ordering::Acquire) {
            return Ok(());
        }
        match fs::remove_file(&self.marker) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    /// Notes that this run ends well, and that the user does not know yet that a part of it
    /// stopped. The next start finds it as a [`BadEnd`]. Call it in place of [`Run::end`].
    ///
    /// # Errors
    ///
    /// Returns an error when the marker cannot get its other name. The next start then takes
    /// this run for a crash.
    pub fn end_with_problem(&self) -> io::Result<()> {
        fs::rename(&self.marker, self.marker.with_extension(PROBLEM))
    }

    /// Finds the runs that ended badly and were not [dismissed](BadEnd::dismiss), the newest
    /// first.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder with the markers cannot be read.
    pub fn earlier_bad_ends(&self) -> io::Result<Vec<BadEnd>> {
        let mut ends = Vec::new();
        let folder = self.marker.parent().unwrap_or(Path::new("."));
        for entry in folder.read_dir()? {
            let marker = entry?.path();
            let id = marker.file_stem().and_then(|stem| stem.to_str());
            let Some(id) = id.and_then(RunId::parse).filter(|id| *id != self.id) else {
                continue;
            };
            let has_end = |end| marker.extension().is_some_and(|found| found == end);
            if has_end(STARTING) {
                self.remove_when_old(&marker);
            } else if has_end(RUNNING) && is_abandoned(&marker) {
                ends.push(BadEnd::new(id, marker, &self.logs));
            } else if has_end(PROBLEM) {
                let mut end = BadEnd::new(id, marker, &self.logs);
                end.came_to_its_end = true;
                ends.push(end);
            }
        }
        ends.sort_by(|one, other| other.id.cmp(&one.id));
        Ok(ends)
    }

    fn remove_when_old(&self, starting: &Path) {
        let modified = |path: &Path| fs::metadata(path).and_then(|found| found.modified());
        if let (Ok(now), Ok(then)) = (modified(&self.marker), modified(starting))
            && now.duration_since(then).is_ok_and(|age| age > LEFT_BEHIND)
        {
            // NOTE: our own design; the file is empty, so the next start can try again.
            drop(fs::remove_file(starting));
        }
    }
}

/// Makes the marker and locks it before it gets its real name, so nobody sees it unlocked.
fn lock_marker(folder: &Path, id: &RunId, marker: &Path) -> io::Result<File> {
    create_private_folder(folder)?;
    let starting = folder.join(format!("{id}.{STARTING}"));
    let mut options = OpenOptions::new();
    let file = options.write(true).create_new(true).open(&starting)?;
    let locked = file
        .try_lock()
        .map_err(io::Error::from)
        .and_then(|()| fs::rename(&starting, marker));
    if let Err(error) = locked {
        drop(file);
        drop(fs::remove_file(&starting));
        return Err(error);
    }
    Ok(file)
}

/// Whether nobody holds the marker any more.
fn is_abandoned(marker: &Path) -> bool {
    let Ok(file) = OpenOptions::new().write(true).open(marker) else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => true,
        // NOTE: our own design; when the system cannot tell, we do not claim a crash.
        Err(TryLockError::WouldBlock | TryLockError::Error(_)) => false,
    }
}

/// An earlier run that did not end well.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BadEnd {
    id: RunId,
    marker: PathBuf,
    reports: Vec<PathBuf>,
    logs: Vec<PathBuf>,
    came_to_its_end: bool,
}

impl BadEnd {
    fn new(id: RunId, marker: PathBuf, logs: &Path) -> Self {
        let mut end = Self {
            id,
            marker,
            reports: Vec::new(),
            logs: Vec::new(),
            came_to_its_end: false,
        };
        // NOTE: our own design; without a readable folder there is nothing to offer, and the
        // bad end itself is still worth telling.
        for file in files_of_runs(logs).unwrap_or_default() {
            if file.run == end.id {
                if file.is_report {
                    end.reports.push(file.path);
                } else {
                    end.logs.push(file.path);
                }
            }
        }
        end
    }

    /// Returns the id of the run, which starts with its date and time.
    #[must_use]
    pub const fn id(&self) -> &RunId {
        &self.id
    }

    /// Whether the app went on until someone ended it, and only a part of it had stopped.
    #[must_use]
    pub const fn came_to_its_end(&self) -> bool {
        self.came_to_its_end
    }

    /// Returns the crash reports. There is none when the process was killed or crashed
    /// outside our own code.
    #[must_use]
    pub fn reports(&self) -> &[PathBuf] {
        &self.reports
    }

    /// Returns the log files, the oldest first.
    #[must_use]
    pub fn logs(&self) -> &[PathBuf] {
        &self.logs
    }

    /// Notes that the user knows about it, so the next start is silent. The reports and logs
    /// stay until the size limit removes them.
    ///
    /// # Errors
    ///
    /// Returns an error when the marker cannot be removed.
    pub fn dismiss(self) -> io::Result<()> {
        match fs::remove_file(&self.marker) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}
