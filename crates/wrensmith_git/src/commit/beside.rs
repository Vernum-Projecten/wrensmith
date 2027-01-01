// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A commit of the person while a commit is copied or undone.
//!
//! Git would take it for the end of that one, with its author. So Git does not know of the copied one for this
//! moment. A file of ours has it meanwhile, because the app can be ended while a hook runs.

use std::fs::{self, File, TryLockError};
use std::io::{self, Read as _, Write as _};
use std::path::PathBuf;
use std::time::SystemTime;

use wrensmith_process::Word;
use wrensmith_project::{Access, save};

use super::make::{Committed, NewCommit};
use crate::locks::{NEW, running_gits};
use crate::names::CommitId;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{GoingOn, State, is_first_pick};

/// Our file in the folder of Git. Whoever makes the commit has a lock on it, and that ends with the program.
const NOTE: &str = "wrensmith-picked";
/// The message that Git keeps for the end of the copied commit. It deletes the file with each commit.
const MESSAGE: &str = "MERGE_MSG";
/// The names under which Git keeps the commit that it copies or undoes.
const COPIED: &str = "CHERRY_PICK_HEAD";
const UNDONE: &str = "REVERT_HEAD";

/// What Git does not know of while the commit is made.
#[derive(Debug, Eq, PartialEq)]
struct Picked {
    name: &'static str,
    commit: CommitId,
    message: Option<Vec<u8>>,
}

impl Picked {
    fn to_bytes(&self) -> Vec<u8> {
        let has_message = if self.message.is_some() {
            "message"
        } else {
            "nothing"
        };
        let mut bytes = format!("{} {} {has_message}\n", self.name, self.commit).into_bytes();
        bytes.extend(self.message.iter().flatten());
        bytes
    }

    /// Reads it, or returns nothing when the app was ended while it wrote the file.
    fn read(bytes: &[u8]) -> Option<Self> {
        let end = bytes.iter().position(|byte| *byte == b'\n')?;
        let (line, message) = bytes.split_at_checked(end)?;
        let mut words = std::str::from_utf8(line).ok()?.split(' ');
        let name = words.next()?;
        Some(Self {
            name: [COPIED, UNDONE].into_iter().find(|known| *known == name)?,
            commit: CommitId::read(words.next()?)?,
            message: (words.next()? == "message")
                .then(|| message.get(1..).unwrap_or_default().to_vec()),
        })
    }
}

impl Repository {
    /// Makes a commit of the person while a commit is copied or undone.
    pub(super) fn commit_beside(
        &self,
        new: &NewCommit,
        state: &State,
        watch: &Watch<'_>,
    ) -> Result<Committed, GitError> {
        let name = match state.going_on {
            Some(GoingOn::Revert) => UNDONE,
            _ => COPIED,
        };
        let commit = self.commit_at(Word::fixed(name), watch)?;
        let message = match fs::read(self.inside().join(MESSAGE)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            message => Some(message?),
        };
        let picked = Picked {
            name,
            commit: commit.ok_or(Problem::NothingGoesOn)?,
            message,
        };
        let without_stop = watch.without_stop();
        let _unfinished = self.runner().begin()?;
        let _note = self.note_down(&picked)?;
        let forget = Order::work(&["update-ref", "--no-deref", "-d", name]);
        let made = self
            .ask(forget, &without_stop)
            .and_then(|_| self.commit(new, watch));
        let is_back = self.give_back(&picked, &without_stop);
        let mut made = made?;
        // The commit is there. The next look tries this again.
        made.left = made.left.or(is_back.err());
        Ok(made)
    }

    fn note(&self) -> PathBuf {
        self.inside().join(NOTE)
    }

    /// Writes the note and returns it with its lock.
    fn note_down(&self, picked: &Picked) -> Result<File, GitError> {
        let mut note = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.note())?;
        match note.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(Problem::Locked.into()),
            Err(TryLockError::Error(_)) => {
                return Err(Problem::NoLock(self.inside().to_owned()).into());
            }
        }
        let written = note
            .set_len(0)
            .and_then(|()| note.write_all(&picked.to_bytes()))
            .and_then(|()| note.sync_all());
        if let Err(error) = written {
            drop(fs::remove_file(self.note()));
            return Err(error.into());
        }
        Ok(note)
    }

    /// Lets Git know of it again, and removes the note after that.
    fn give_back(&self, picked: &Picked, watch: &Watch<'_>) -> Result<(), GitError> {
        let is_there = self.commit_at(Word::fixed(picked.name), watch)?.is_some();
        let message = self.inside().join(MESSAGE);
        if let Some(text) = picked.message.as_ref().filter(|_| !message.exists()) {
            save(&message, text, Access::LikeOtherFiles)?;
        }
        if !is_there {
            let again = Order::work(&["update-ref", "--no-deref", picked.name]);
            self.ask(again.word(picked.commit.word()), watch)?;
        }
        Ok(fs::remove_file(self.note())?)
    }

    /// Lets Git know again of a commit that the app had taken away when it was ended.
    ///
    /// Nothing happens while somebody makes that commit. A Git that went on after the app counts too, because it
    /// would delete the name again at its end.
    pub(crate) fn bring_back_picked(&self, watch: &Watch<'_>) {
        // NOTE: our own design; a look has an answer without this too, and the note stays for the next one.
        if let Err(error) = self.try_to_bring_back(watch) {
            tracing::warn!(%error, "a commit that is copied is not back yet");
        }
    }

    fn try_to_bring_back(&self, watch: &Watch<'_>) -> Result<(), GitError> {
        let note = match File::open(self.note()) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            note => note?,
        };
        if note.try_lock().is_err() {
            return Ok(());
        }
        let mut bytes = Vec::new();
        // Windows lets only the holder of the lock read, so this reads the open file.
        (&note)
            .take(note.metadata()?.len())
            .read_to_end(&mut bytes)?;
        // Another look can have done it before this one had the lock.
        if !self.note().exists() {
            return Ok(());
        }
        let picked = Picked::read(&bytes);
        let Some(picked) = picked.filter(|picked| self.can_come_back(picked)) else {
            return Ok(fs::remove_file(self.note())?);
        };
        let age = SystemTime::now().duration_since(note.metadata()?.modified()?);
        if age.unwrap_or_default() < NEW && !running_gits()?.is_empty() {
            return Ok(());
        }
        self.give_back(&picked, &watch.without_stop())
    }

    /// Says whether Git can still be in the middle of it. The person can have gone on in a terminal.
    fn can_come_back(&self, picked: &Picked) -> bool {
        let others = ["rebase-merge", "rebase-apply", "MERGE_HEAD"].into_iter();
        let mut others = others.chain([COPIED, UNDONE].into_iter().filter(|it| *it != picked.name));
        !others.any(|name| self.inside().join(name).exists()) && is_first_pick(self, &picked.commit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_read_as_it_was_written() -> Result<(), Box<dyn std::error::Error>> {
        let commit = CommitId::read(&"a".repeat(40)).ok_or("a number")?;
        for message in [
            None,
            Some(Vec::new()),
            Some(b"One\n\n\xff nothing\n".to_vec()),
        ] {
            let picked = Picked {
                name: UNDONE,
                commit: commit.clone(),
                message,
            };
            let bytes = picked.to_bytes();
            assert_eq!(Picked::read(&bytes).as_ref(), Some(&picked));
            // Without the end of the first line it is a half one.
            assert_eq!(Picked::read(bytes.get(..45).ok_or("longer")?), None);
        }
        assert_eq!(Picked::read(b""), None);
        Ok(())
    }
}
