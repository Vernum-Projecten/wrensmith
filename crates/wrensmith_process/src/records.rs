// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes down what runs, so that the next start can find what a crash left behind.
//!
//! The file says how each program is recognized, and never its arguments or its environment.
//! On Windows the system ends everything itself, so nothing is written there.

use std::path::PathBuf;
#[cfg(unix)]
use std::{fs, io, path::Path, time::Duration};

#[cfg(unix)]
use serde::{Deserialize, Serialize};

#[cfg(unix)]
use crate::ending::{Force, Kin, Mark, boot, one};
#[cfg(unix)]
use crate::launch::EndError;

/// The version of the file.
#[cfg(unix)]
const VERSION: u32 = 1;

/// Is what one running app says about its programs.
#[cfg(unix)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Record {
    version: u32,
    /// Another start of the computer has another text here. `None` means unknown.
    boot: Option<String>,
    app: Mark,
    programs: Vec<Recorded>,
}

/// Is one program in a [`Record`].
#[cfg(unix)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Recorded {
    name: String,
    session: u32,
    held: bool,
    known: Vec<Mark>,
}

#[cfg(unix)]
impl Recorded {
    pub(crate) fn new(name: &str, kin: &Kin) -> Self {
        Self {
            name: name.into(),
            session: kin.session(),
            held: kin.is_held(),
            known: kin.known().collect(),
        }
    }

    pub(crate) fn kin(&self) -> Kin {
        Kin::new(self.session, self.held, self.known.iter().copied())
    }
}

#[cfg(unix)]
impl Record {
    pub(crate) fn new(app: Mark, programs: Vec<Recorded>) -> Self {
        Self {
            version: VERSION,
            boot: boot(),
            app,
            programs,
        }
    }

    pub(crate) fn programs(&self) -> &[Recorded] {
        &self.programs
    }

    fn file(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{}-{}.json", self.app.id, self.app.started))
    }

    /// Replaces the file of this app, or takes it away when nothing runs.
    ///
    /// The file only matters until the computer stops, so it does not wait for the disk.
    pub(crate) fn save(&self, folder: &Path) -> io::Result<()> {
        let file = self.file(folder);
        if self.programs.is_empty() {
            return match fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                Ok(()) | Err(_) => Ok(()),
            };
        }
        fs::create_dir_all(folder)?;
        let new = file.with_extension("new");
        fs::write(&new, serde_json::to_vec(self)?)?;
        fs::rename(new, file)
    }
}

/// Is what an earlier run of the app left behind.
#[derive(Debug, Default)]
pub struct Leftovers {
    /// Programs that still run. Nothing ends them until someone asks for it.
    pub programs: Vec<Leftover>,
    /// Files that a newer version of the app wrote, or that are damaged or incomplete. What they
    /// stand for is unknown.
    pub unreadable: Vec<PathBuf>,
}

/// Is a program of an earlier run that still runs.
#[derive(Debug)]
pub struct Leftover {
    name: String,
    #[cfg(unix)]
    kin: Kin,
}

impl Leftover {
    /// Returns the name of the program, to show to the user.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Ends the program and everything that it started, if it is still the same one.
    ///
    /// It is asked first, and what is left after `limit` is ended by the system.
    ///
    /// # Errors
    ///
    /// Returns an [`EndError`] when a process stays or the processes cannot be listed.
    #[cfg(unix)]
    pub fn end(mut self, limit: Duration) -> Result<(), EndError> {
        end_all(std::slice::from_mut(&mut self.kin), limit)
    }
}

/// Finds what earlier runs left behind, and takes away the files that are done with.
#[cfg(unix)]
pub(crate) fn leftovers(folder: &Path) -> Leftovers {
    let mut found = Leftovers::default();
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                found.unreadable.push(folder.into());
            }
            return found;
        }
    };
    let now = boot();
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none_or(|ending| ending != "json") {
            continue;
        }
        let record = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
            .filter(|record| record.version == VERSION);
        let Some(record) = record else {
            found.unreadable.push(path);
            continue;
        };
        if record.boot.is_none() || now.is_none() {
            found.unreadable.push(path);
            continue;
        }
        let same_run = record.boot == now;
        if same_run && one(record.app.id).is_some_and(|row| row.mark == record.app) {
            // Another window of the app still runs and looks after its own programs.
            continue;
        }
        let before = found.programs.len();
        if same_run {
            for program in &record.programs {
                // Much time can have passed, so only a process that we saw ourselves counts.
                let mut kin = program.kin();
                kin.let_go();
                match kin.look() {
                    Ok(false) => {}
                    Ok(true) => found.programs.push(Leftover {
                        name: program.name.clone(),
                        kin,
                    }),
                    Err(error) => {
                        tracing::warn!(%error, "the processes cannot be listed");
                        found.unreadable.push(path.clone());
                    }
                }
            }
        }
        if found.programs.len() == before
            && !found.unreadable.contains(&path)
            && let Err(error) = fs::remove_file(&path)
        {
            tracing::debug!(%error, "an old list of programs stays");
        }
    }
    found
}

/// Ends programs that are not children of this process.
#[cfg(unix)]
pub(crate) fn end_all(programs: &mut [Kin], limit: Duration) -> Result<(), EndError> {
    const FORCED: Duration = Duration::from_secs(5);
    const PAUSE: Duration = Duration::from_millis(20);
    let begun = std::time::Instant::now();
    let mut force = Force::Ask;
    let mut told = false;
    loop {
        let mut left = false;
        for kin in &mut *programs {
            left |= kin.look()?;
        }
        if !left {
            return Ok(());
        }
        if begun.elapsed() >= limit {
            force = Force::End;
        }
        if begun.elapsed() >= limit.saturating_add(FORCED) {
            return Err(EndError::StillRunning);
        }
        if force == Force::End || !told {
            for kin in &mut *programs {
                kin.signal(force)?;
            }
            told = true;
        }
        std::thread::sleep(PAUSE);
    }
}

#[cfg(all(test, unix))]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use super::*;

    fn record(folder: &Path, app: Mark, version: u32) -> io::Result<PathBuf> {
        let mark = Mark { id: 1, started: 0 };
        let mut record = Record::new(
            app,
            vec![Recorded::new("cargo", &Kin::new(1, true, [mark]))],
        );
        record.version = version;
        record.save(folder)?;
        Ok(record.file(folder))
    }

    const GONE: Mark = Mark {
        id: u32::MAX,
        started: 1,
    };

    #[test]
    fn a_program_with_the_same_number_is_not_a_leftover() -> io::Result<()> {
        // Process 1 always runs, and it did not start at moment 0 of our list.
        let folder = tempfile::tempdir()?;
        let file = record(folder.path(), GONE, VERSION)?;
        let found = leftovers(folder.path());
        assert!(found.programs.is_empty() && found.unreadable.is_empty());
        assert!(!file.exists());
        Ok(())
    }

    #[test]
    fn the_file_of_an_app_that_runs_is_left_alone() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let this = one(std::process::id()).expect("this process").mark;
        let file = record(folder.path(), this, VERSION)?;
        assert!(leftovers(folder.path()).programs.is_empty());
        assert!(file.exists());
        Ok(())
    }

    #[test]
    fn a_file_of_a_newer_version_is_reported_and_stays() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let newer = record(folder.path(), GONE, VERSION + 1)?;
        let damaged = folder.path().join("damaged.json");
        fs::write(&damaged, "{")?;
        let mut found = leftovers(folder.path()).unreadable;
        found.sort();
        let mut expected = vec![newer.clone(), damaged];
        expected.sort();
        assert_eq!(found, expected);
        assert!(newer.exists());
        Ok(())
    }

    #[test]
    fn after_a_new_start_of_the_computer_nothing_is_left() -> io::Result<()> {
        // This process lives, but the list is of another run of the computer.
        let folder = tempfile::tempdir()?;
        let this = one(std::process::id()).expect("this process").mark;
        let kin = Kin::new(this.id, true, [this]);
        let mut record = Record::new(GONE, vec![Recorded::new("cargo", &kin)]);
        record.boot = Some("an earlier run".into());
        record.save(folder.path())?;
        let found = leftovers(folder.path());
        assert!(found.programs.is_empty() && found.unreadable.is_empty());

        record.boot = None;
        record.save(folder.path())?;
        assert_eq!(leftovers(folder.path()).unreadable.len(), 1);
        Ok(())
    }

    #[test]
    fn a_folder_that_does_not_exist_holds_nothing() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let found = leftovers(&folder.path().join("none"));
        assert!(found.programs.is_empty() && found.unreadable.is_empty());
        Ok(())
    }

    #[test]
    fn an_empty_list_takes_the_file_away() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = record(folder.path(), GONE, VERSION)?;
        assert!(file.exists());
        let empty = Record::new(GONE, Vec::new());
        empty.save(folder.path())?;
        empty.save(folder.path())?;
        assert!(!file.exists());
        Ok(())
    }
}
