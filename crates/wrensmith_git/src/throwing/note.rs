// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

use wrensmith_project::create_private_folder;

use super::aside::{COMING, FILES, IGNORE, PREFIX, ROOM, THROWN};
use crate::names::RepoPath;
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};

/// A file in the data of the app that has the name of one of our folders in a project.
///
/// A folder without one is not ours, whatever its name is. The note is locked as long as somebody works
/// with the folder, and the lock goes away with the program that has it, however it ended.
#[derive(Debug)]
pub(super) struct Note {
    /// Keeps the lock.
    _file: File,
    is_held: bool,
    place: PathBuf,
    folder: PathBuf,
}

impl Note {
    /// Makes a note and then its folder in the project.
    pub(super) fn make(notes: &Path, top: &Path) -> Result<Self, GitError> {
        create_private_folder(notes)?;
        let note = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(16)
            .tempfile_in(notes)?;
        let (mut file, place) = note.keep().map_err(|error| error.error)?;
        let name = place.file_name().unwrap_or_default();
        let folder = top.join(name);
        let made = file
            .lock()
            .map_err(|_error| Problem::NoLock(notes.to_owned()).into())
            .and_then(|()| {
                file.write_all(top.as_os_str().as_encoded_bytes())?;
                file.sync_all()?;
                Ok(fs::DirBuilder::new().create(&folder)?)
            });
        if let Err(error) = made {
            drop(fs::remove_file(place));
            return Err(error);
        }
        let note = Self {
            _file: file,
            is_held: true,
            place,
            folder,
        };
        // Git and the checkpoints leave a folder out that ignores all of itself.
        if let Err(error) = fs::write(note.folder.join(IGNORE), "*\n") {
            note.end();
            return Err(error.into());
        }
        Ok(note)
    }

    /// Finds the notes for folders in this project that nobody works with.
    pub(super) fn all(notes: &Path, top: &Path) -> Vec<Self> {
        let entries = notes.read_dir().into_iter().flatten().flatten();
        let notes = entries.filter_map(|entry| Self::open(notes, top, &entry.file_name()));
        notes.filter_map(Result::ok).collect()
    }

    /// Takes the note of one folder, or nothing when it has none.
    pub(super) fn of(notes: &Path, top: &Path, name: &OsStr) -> Result<Option<Self>, GitError> {
        let note = Self::open(notes, top, name).transpose();
        let note = note.map_err(|_in_use| Problem::Locked)?;
        if note.as_ref().is_some_and(|note| !note.is_held) {
            return Err(Problem::NoLock(notes.to_owned()).into());
        }
        Ok(note)
    }

    /// Opens a note. An error says that somebody works with its folder.
    fn open(notes: &Path, top: &Path, name: &OsStr) -> Option<Result<Self, InUse>> {
        let place = notes.join(name);
        let file = File::open(&place).ok()?;
        let is_held = match file.try_lock() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock) => return Some(Err(InUse)),
            // The folder is still shown then, and nothing is done with it.
            Err(TryLockError::Error(_)) => false,
        };
        let folder = top.join(name);
        // A link would lead to a folder of somebody else.
        if folder.symlink_metadata().is_ok_and(|file| file.is_dir()) {
            return Some(Ok(Self {
                _file: file,
                is_held,
                place,
                folder,
            }));
        }
        let mut of = Vec::new();
        // Windows lets only the holder of the lock read, so this reads the open file.
        let is_read = file.take(LONGEST).read_to_end(&mut of).is_ok();
        if is_read && is_held && of == top.as_os_str().as_encoded_bytes() {
            // The person deleted the folder, or the app ended before it was made.
            drop(fs::remove_file(place));
        }
        None
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Removes the folder with its note when no file is left in it, and says whether that is so.
    pub(super) fn end(self) -> bool {
        if !self.is_held || !files_in(&self.folder).is_empty() {
            return false;
        }
        remove_empty(&self.folder.join(FILES));
        // The app made these itself, or they were thrown away for good.
        let parts = [COMING, THROWN].map(|part| fs::remove_dir_all(self.folder.join(part)));
        let files = [ROOM, IGNORE].map(|file| fs::remove_file(self.folder.join(file)));
        let is_left = |done: &io::Result<()>| {
            let error = done.as_ref().err();
            error.is_some_and(|error| error.kind() != io::ErrorKind::NotFound)
        };
        if parts.iter().chain(&files).any(is_left) {
            // The next look tries it again.
            tracing::warn!("a folder for thrown away files stays");
            return true;
        }
        // It stays when somebody put another file there. Git shows that one now.
        drop(fs::remove_dir(&self.folder));
        drop(fs::remove_file(&self.place));
        true
    }
}

/// No path is longer.
const LONGEST: u64 = 128 * 1024;

/// Somebody works with the folder.
#[derive(Debug)]
struct InUse;

/// Returns the files that were thrown away into this folder, by the names that they had.
pub(super) fn files_in(folder: &Path) -> Vec<RepoPath> {
    let files = OnDisk::at(&RepoPath::from_git(FILES.as_bytes()), folder, usize::MAX).files();
    let names = files
        .iter()
        .filter_map(|file| file.foreign().raw().strip_prefix(FILES).ok());
    let mut names: Vec<RepoPath> = names
        .map(|name| RepoPath::from_git(name.as_os_str().as_encoded_bytes()))
        .collect();
    names.sort();
    names
}

/// Removes a folder with all empty ones in it. A file in it keeps it.
pub(super) fn remove_empty(folder: &Path) {
    if let Ok(entries) = folder.read_dir() {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                remove_empty(&entry.path());
            }
        }
    }
    drop(fs::remove_dir(folder));
}
