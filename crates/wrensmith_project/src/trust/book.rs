// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{fmt, thread};

use toml_edit::{DocumentMut, value};

use super::FolderMark;
use super::file::{Entry, FOLDER, find, table};
use super::id::hex;
use super::proof::TrustEnded;
use crate::document::{self, ChangeError, Changed};
use crate::kept::{self, FIRST, ListError};
use crate::save::{Access, ChangeLock, StillHeld};
use wrensmith_place::ProjectRoot;

/// Where answers of the user stand.
#[derive(Clone)]
pub(super) enum Book {
    /// In a file, for the next start too.
    File(PathBuf),
    /// In the memory of the app, for folders whose mark means nothing after the disk was away.
    Memory(Arc<Mutex<Kept>>),
}

/// Answers in the memory of the app.
#[derive(Default)]
pub(super) struct Kept {
    document: DocumentMut,
    /// The marks of the folders that the answers are about, each with its name. They hold the folders, because
    /// only a held folder keeps its number on every disk.
    held: BTreeMap<String, FolderMark>,
}

impl Kept {
    /// Ends the answers about a folder that is gone, before another one can get its number.
    fn end_what_is_over(&mut self) {
        for (name, mark) in self.held.extract_if(.., |_, mark| mark.is_over()) {
            if let Some(table) = table(&mut self.document, &name) {
                table.insert(FOLDER, value(mark.of_no_folder().as_str()));
            }
        }
    }

    /// Lets go of the folders without an answer.
    fn let_go(&mut self) {
        let Self { document, held } = self;
        held.retain(|name, mark| {
            find(document, name).is_some_and(|entry| entry.folder.as_ref() == Some(mark))
        });
    }
}

/// The answers cannot be read.
#[derive(Debug)]
pub(super) struct NoAnswers;

impl Book {
    pub(super) fn until_the_app_ends() -> Self {
        Self::Memory(Arc::default())
    }

    /// Returns the name that a folder has here, or nothing when no text file can hold it.
    pub(super) fn name(&self, root: &ProjectRoot) -> Option<String> {
        match self {
            Self::File(_) => root.unreadable().is_none().then(|| root.readable()),
            // This form tells apart what no text can.
            Self::Memory(_) => Some(hex(root.folder().as_os_str().as_encoded_bytes())),
        }
    }

    pub(super) fn read(&self) -> Result<Option<DocumentMut>, ListError> {
        match self {
            Self::File(path) => kept::read(path, FIRST),
            Self::Memory(all) => Ok(Some(lock(all).document.clone())),
        }
    }

    pub(super) fn change(
        &self,
        file: &ChangeLock,
        edit: &dyn Fn(&mut DocumentMut),
    ) -> Result<Changed, ChangeError> {
        match self {
            Self::File(path) => {
                let _held = file
                    .hold()
                    .map_err(|StillHeld| ChangeError::Busy(path.clone()))?;
                document::change(path, FIRST, Access::OnlyUser, &|document| {
                    edit(document);
                    Ok(())
                })
            }
            Self::Memory(all) => {
                let mut all = lock(all);
                edit(&mut all.document);
                all.let_go();
                Ok(Changed::default())
            }
        }
    }

    /// Holds the folder with this mark until the answer about it ends.
    pub(super) fn hold(&self, name: &str, mark: &FolderMark) {
        if let Self::Memory(all) = self {
            lock(all).held.insert(name.to_owned(), mark.clone());
        }
    }

    /// Reads the answers about a project again, or nothing when the user took them back.
    ///
    /// A virus scanner can hold the file for a moment, and another program empties it before it writes, so
    /// this tries for a fifth of a second. An empty file never says that the user took something back.
    pub(super) fn answers(&self, root: &ProjectRoot) -> Result<Option<Entry>, NoAnswers> {
        const TRIES: u32 = 10;
        const PAUSE: Duration = Duration::from_millis(20);
        let mut tries = 0;
        let document = loop {
            match self.read() {
                Ok(Some(document)) if !document.is_empty() || matches!(self, Self::Memory(_)) => {
                    break document;
                }
                // Waiting changes nothing about these.
                Err(ListError::Broken { .. } | ListError::Newer { .. }) => return Err(NoAnswers),
                Ok(_) | Err(ListError::Unreadable { .. }) if tries >= TRIES => {
                    return Err(NoAnswers);
                }
                Ok(_) | Err(ListError::Unreadable { .. }) => {}
            }
            tries = tries.saturating_add(1);
            thread::sleep(PAUSE);
        };
        Ok(self.name(root).and_then(|name| find(&document, &name)))
    }

    /// Says whether the answers here are still about the folder with this mark.
    ///
    /// Another disk can have been in its place in the meantime, and the user can have agreed to that one. In a
    /// file only the answers themselves say so, because their marks last.
    pub(super) fn is_about(&self, root: &ProjectRoot, mark: &FolderMark) -> Result<(), TrustEnded> {
        let Self::Memory(all) = self else {
            return Ok(());
        };
        let entry = self
            .name(root)
            .and_then(|name| find(&lock(all).document, &name));
        match entry {
            Some(entry) if entry.folder.as_ref() == Some(mark) => Ok(()),
            Some(_) => Err(TrustEnded::DiskWasAway),
            None => Err(TrustEnded::TakenBack),
        }
    }

    /// Notes that the disk of the folder with this mark was away, so that the answers about it end in every
    /// window. The user can have agreed to another disk since then, and that answer goes on.
    pub(super) fn note_that_it_was_away(&self, root: &ProjectRoot, mark: &FolderMark) {
        let (Self::Memory(all), Some(name)) = (self, self.name(root)) else {
            return;
        };
        let mut all = lock(all);
        let is_about_it =
            find(&all.document, &name).is_some_and(|entry| entry.folder.as_ref() == Some(mark));
        if is_about_it && let Some(table) = table(&mut all.document, &name) {
            table.remove(FOLDER);
        }
        all.let_go();
    }
}

/// Returns the answers that still count.
fn lock(all: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
    all.end_what_is_over();
    all
}

impl PartialEq for Book {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File(one), Self::File(other)) => one == other,
            (Self::Memory(one), Self::Memory(other)) => Arc::ptr_eq(one, other),
            _ => false,
        }
    }
}

impl Eq for Book {}

impl fmt::Debug for Book {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::File(_) => "File",
            Self::Memory(_) => "Memory",
        })
    }
}
