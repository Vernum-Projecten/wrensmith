// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use wrensmith_process::running_programs;
use wrensmith_project::move_to_free_place;

use crate::problem::{GitError, Problem};
use crate::repository::Repository;

/// A file with which Git keeps others away from a part of the repository, such as `index.lock`.
///
/// Git removes it at the end, also after an ordinary signal. When it is ended hard, or the computer stops,
/// the file stays, and then every later command says that another Git works there.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Lock {
    /// The file.
    pub file: PathBuf,
    /// When Git wrote it last. Show the person how long ago that was.
    pub since: SystemTime,
    /// Who holds it, as far as the app knows.
    pub held_by: HeldBy,
    size: u64,
}

/// Who holds a [`Lock`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeldBy {
    /// The Git that made it is gone, or no Git runs on this computer and the lock is older than a minute.
    /// [`Repository::remove_lock`] can remove it after a yes of the person.
    Nobody,
    /// The Git that made it still runs. Wait for it.
    Git {
        /// Its number in the system.
        process: u32,
    },
    /// The lock is new, or some Git runs on this computer and nothing tells whether it is this one. Wait, or
    /// let the person end that program, and look again.
    NotKnown,
}

/// Programs with Git built in show no Git that runs, and hold a lock for a moment only.
const NEW: Duration = Duration::from_mins(1);

/// The end of the name of every lock.
const LOCK: &str = ".lock";
/// The same for the file with the number of the Git that holds it.
const HOLDER: &str = "~pid.lock";
/// The folders in the repository with locks. `refs` has one for each branch.
const FOLDERS: [&str; 6] = [
    "",
    "info",
    "objects/info",
    "objects/pack",
    "reftable",
    "sequencer",
];

impl Repository {
    /// Lists the locks in the repository. It starts no program.
    ///
    /// Ask after [`Problem::Locked`]. A repository that nobody works in has none.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Files`] when the system does not say which programs run.
    pub fn locks(&self) -> Result<Vec<Lock>, GitError> {
        let mut files = Vec::new();
        for around in [self.inside(), self.shared()] {
            for folder in FOLDERS {
                locks_in(&around.join(folder), false, &mut files);
            }
            locks_in(&around.join("refs"), true, &mut files);
        }
        files.sort();
        files.dedup();
        if files.is_empty() {
            return Ok(Vec::new());
        }
        // The files come first. A Git that began after this look cannot hold one of them.
        let seen: Vec<_> = files
            .into_iter()
            .filter_map(|file| {
                let about = file.symlink_metadata().ok()?;
                let holder = holder_of(&file, &about);
                Some((file, about, holder))
            })
            .collect();
        let running = running_programs(|name| name == "git" || name.starts_with("git-"))?;
        let locks = seen.into_iter().map(|(file, about, holder)| {
            let since = about.modified()?;
            let age = SystemTime::now().duration_since(since).unwrap_or_default();
            let held_by = match holder {
                Some(process) if running.contains(&process) => HeldBy::Git { process },
                Some(_gone) => HeldBy::Nobody,
                None if running.is_empty() && age > NEW => HeldBy::Nobody,
                None => HeldBy::NotKnown,
            };
            Ok(Lock {
                file,
                since,
                held_by,
                size: about.len(),
            })
        });
        Ok(locks.collect::<io::Result<_>>()?)
    }

    /// Removes a lock that a Git left behind. Ask the person before, with the name and the age of the file.
    ///
    /// The app cannot see a Git on another computer or in a virtual machine that works in the same folder. So
    /// say in the question that no other one may work there.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Locked`] when somebody can still hold it or it is another lock by now, and
    /// [`Problem::Files`] when it cannot be removed. It is still there then.
    pub fn remove_lock(&self, lock: &Lock) -> Result<(), GitError> {
        let is_same = |now: &Lock| now == lock && now.held_by == HeldBy::Nobody;
        if !self.locks()?.iter().any(is_same) {
            return Err(Problem::Locked.into());
        }
        // Another program can remove it and lock again in this moment. Moving takes whatever is there in one
        // step, and only then it is compared.
        let aside = tempfile::Builder::new()
            .prefix("wrensmith-lock-")
            .tempdir_in(self.inside())?;
        let taken = aside.path().join("lock");
        fs::rename(&lock.file, &taken)?;
        let about = taken.symlink_metadata()?;
        if about.len() != lock.size || about.modified()? != lock.since {
            move_to_free_place(&taken, &lock.file)?;
            return Err(Problem::Locked.into());
        }
        match fs::remove_file(beside(&lock.file)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

/// Collects the locks of a folder. It follows no link.
fn locks_in(folder: &Path, goes_deeper: bool, found: &mut Vec<PathBuf>) {
    // NOTE: our own design; a folder that is missing or cannot be read shows no lock, and Git still says so.
    let Ok(entries) = folder.read_dir() else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let ends_with = |end: &str| name.as_encoded_bytes().ends_with(end.as_bytes());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                if goes_deeper {
                    locks_in(&entry.path(), true, found);
                }
            }
            Ok(_) if ends_with(LOCK) && !ends_with(HOLDER) => found.push(entry.path()),
            _ => {}
        }
    }
}

/// Returns the place where Git writes its number for a lock: `index~pid.lock` for `index.lock`.
fn beside(lock: &Path) -> PathBuf {
    let mut name = lock.file_stem().unwrap_or(OsStr::new("")).to_owned();
    name.push(HOLDER);
    lock.with_file_name(name)
}

/// Reads the number of the Git that made a lock.
///
/// The number can be left from an earlier lock. Git writes it after it made the lock, so an older one says
/// nothing about this one.
fn holder_of(lock: &Path, about: &Metadata) -> Option<u32> {
    const LONGEST: u64 = 32;
    let file = beside(lock);
    let numbers = file.symlink_metadata().ok()?;
    if !numbers.is_file() || numbers.len() > LONGEST {
        return None;
    }
    if numbers.modified().ok()? < about.created().ok()? {
        return None;
    }
    let text = fs::read_to_string(file).ok()?;
    text.trim_end().strip_prefix("pid ")?.parse().ok()
}
