// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha2::{Digest as _, Sha256};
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
    /// The checksum of what is in it, or nothing when nobody can read it.
    content: Option<[u8; 32]>,
}

/// Who holds a [`Lock`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeldBy {
    /// The Git that made it is gone, or no Git runs on this computer and the lock is older than a minute.
    /// [`Repository::remove_lock`] can remove it after a yes of the person.
    Nobody,
    /// A Git with the number of the one that made it runs. The system gives a number out again, so it can be another
    /// one. Say to the person: "A Git with the number 123 runs, so the lock may still be in use. End it, or wait, and
    /// look again."
    Git {
        /// Its number in the system.
        process: u32,
    },
    /// The lock is new, or some Git runs on this computer and nothing tells whether it is this one. Wait, or
    /// let the person end that program, and look again.
    NotKnown,
}

/// Programs with Git built in show no Git that runs, and hold a lock for a moment only.
pub(crate) const NEW: Duration = Duration::from_mins(1);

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
        let seen: Vec<Seen> = files.into_iter().filter_map(Seen::at).collect();
        let running = running_gits()?;
        let locks = seen.into_iter().map(|seen| seen.held(&running));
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
    /// [`Problem::Files`] when it cannot be removed. It is still there then. When another lock came to its place
    /// meanwhile, it is where [`Problem::KeptElsewhere`] says.
    pub fn remove_lock(&self, lock: &Lock) -> Result<(), GitError> {
        if !self.locks()?.iter().any(|now| lock.is_still(now)) {
            return Err(Problem::Locked.into());
        }
        lock.go(self.inside(), running_gits)
    }
}

impl Lock {
    /// Removes the lock, or puts it back when it is not this one or somebody holds it.
    ///
    /// Another program can remove it and lock again in this moment. Moving takes whatever is there in one step, and
    /// only then it is certain what goes. `around` is a folder on the same disk.
    fn go(
        &self,
        around: &Path,
        running: impl FnOnce() -> io::Result<BTreeSet<u32>>,
    ) -> Result<(), GitError> {
        let aside = tempfile::Builder::new()
            .prefix("wrensmith-lock-")
            .tempdir_in(around)?;
        let taken = aside.path().join("lock");
        fs::rename(&self.file, &taken)?;
        let refused = match self.was_taken_to(&taken, running) {
            Ok(true) => None,
            Ok(false) => Some(Problem::Locked.into()),
            Err(error) => Some(error.into()),
        };
        if let Some(refused) = refused {
            return Err(back_to_its_place(aside, &taken, &self.file).unwrap_or(refused));
        }
        match fs::remove_file(beside(&self.file)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// Says whether this is the same one after another look, and nobody holds it.
    fn is_still(&self, now: &Self) -> bool {
        self == now && now.held_by == HeldBy::Nobody && now.content.is_some()
    }

    /// Says whether the file that was moved to `taken` is this one, and nobody holds it.
    ///
    /// Two locks can have the same size and time, and often both are empty. So this asks again who holds the one
    /// that was taken. Its Git runs, if there is one.
    fn was_taken_to(
        &self,
        taken: &Path,
        running: impl FnOnce() -> io::Result<BTreeSet<u32>>,
    ) -> io::Result<bool> {
        let seen = Seen::moved(self.file.clone(), taken);
        let Some(seen) = seen else {
            return Ok(false);
        };
        Ok(self.is_still(&seen.held(&running()?)?))
    }
}

/// A lock before anybody asked which programs run.
struct Seen {
    file: PathBuf,
    about: Metadata,
    holder: Option<u32>,
    content: Option<[u8; 32]>,
}

impl Seen {
    fn at(file: PathBuf) -> Option<Self> {
        let now = file.clone();
        Self::moved(file, &now)
    }

    /// Looks at the lock `file` that lies at `now`.
    fn moved(file: PathBuf, now: &Path) -> Option<Self> {
        let about = now.symlink_metadata().ok()?;
        Some(Self {
            holder: holder_of(&file, &about),
            content: about.is_file().then(|| checksum(now).ok()).flatten(),
            file,
            about,
        })
    }

    fn held(self, running: &BTreeSet<u32>) -> io::Result<Lock> {
        let since = self.about.modified()?;
        let age = SystemTime::now().duration_since(since).unwrap_or_default();
        let held_by = match self.holder {
            Some(process) if running.contains(&process) => HeldBy::Git { process },
            Some(_gone) => HeldBy::Nobody,
            None if running.is_empty() && age > NEW => HeldBy::Nobody,
            None => HeldBy::NotKnown,
        };
        Ok(Lock {
            file: self.file,
            since,
            held_by,
            content: self.content,
        })
    }
}

pub(crate) fn running_gits() -> io::Result<BTreeSet<u32>> {
    running_programs(|name| name == "git" || name.starts_with("git-"))
}

fn checksum(file: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(file)?;
    let mut sum = Sha256::new();
    let mut part = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut part)?;
        let Some(new) = part.get(..read).filter(|new| !new.is_empty()) else {
            return Ok(sum.finalize().into());
        };
        sum.update(new);
    }
}

/// Puts a lock back that stays. When another one came to its place, it says where the lock is.
fn back_to_its_place(aside: tempfile::TempDir, taken: &Path, place: &Path) -> Option<GitError> {
    let stays = move_to_free_place(taken, place).is_err();
    stays.then(|| Problem::KeptElsewhere(aside.keep()).into())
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

#[cfg(test)]
mod tests {
    #![expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]

    use super::*;

    #[test]
    fn a_lock_that_stays_goes_back_or_is_named() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let place = folder.path().join("index.lock");
        for is_taken in [false, true] {
            let aside = tempfile::tempdir_in(folder.path())?;
            let taken = aside.path().join("lock");
            fs::write(&taken, "old")?;
            let error = back_to_its_place(aside, &taken, &place);
            if is_taken {
                let Some(Problem::KeptElsewhere(folder)) = error.as_ref().map(GitError::problem)
                else {
                    return Err(io::Error::other(format!("{error:?}")));
                };
                assert_eq!(fs::read_to_string(folder.join("lock"))?, "old");
            } else {
                assert!(error.is_none());
                assert_eq!(fs::read_to_string(&place)?, "old");
            }
            fs::write(&place, "new")?;
        }
        assert_eq!(fs::read_to_string(&place)?, "new");
        Ok(())
    }

    /// The app looks, and another program locks before the app takes the file away.
    #[test]
    fn a_lock_that_came_after_the_look_is_no_old_one() -> io::Result<()> {
        const GONE: u32 = 4_000_000_000;
        const HERE: u32 = 7;
        let folder = tempfile::tempdir()?;
        let [file, taken] = ["index.lock", "taken"].map(|name| folder.path().join(name));
        let running = || Ok(BTreeSet::from([HERE]));
        fs::write(&file, "half")?;
        fs::write(beside(&file), format!("pid {GONE}\n"))?;
        let seen = Seen::at(file.clone()).ok_or(io::ErrorKind::NotFound)?;
        let lock = seen.held(&running()?)?;
        let write_taken = |text: &str| -> io::Result<()> {
            fs::write(&taken, text)?;
            File::options()
                .write(true)
                .open(&taken)?
                .set_modified(lock.since)
        };
        write_taken("half")?;
        fs::write(beside(&file), format!("pid {GONE}\n"))?;
        assert!(lock.was_taken_to(&taken, running)?);
        // The other one has the same size and time.
        write_taken("HALF")?;
        assert!(!lock.was_taken_to(&taken, running)?);
        // And this one has the same content too, and somebody holds it.
        write_taken("half")?;
        fs::write(beside(&file), format!("pid {HERE}\n"))?;
        assert!(!lock.was_taken_to(&taken, running)?);
        // Such a one is in its place again after a try to remove the old one, with nothing beside it.
        fs::remove_file(&taken)?;
        let refused = lock.go(folder.path(), running);
        assert!(matches!(refused, Err(error) if matches!(error.problem(), Problem::Locked)));
        assert_eq!(fs::read_to_string(&file)?, "half");
        assert_eq!(folder.path().read_dir()?.count(), 2);
        // Without its Git it goes.
        assert!(lock.go(folder.path(), || Ok(BTreeSet::new())).is_ok());
        assert_eq!(folder.path().read_dir()?.count(), 0);
        Ok(())
    }
}
