// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File, Metadata};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use wrensmith_process::{RequestError, Word};
use wrensmith_project::{Access, move_to_free_place, save};

use super::InCheckpoint;
use super::note::{Note, remove_empty};
use crate::names::RepoPath;
use crate::on_disk::{OnDisk, true_name};
use crate::problem::{GitError, Problem};

/// How our folders in a project begin.
pub(super) const PREFIX: &str = ".wrensmith-thrown-away-";
/// The part of the folder for files that go.
pub(super) const FILES: &str = "files";
/// The same part when everything is done, and nothing in it is needed any more.
pub(super) const THROWN: &str = "done";
/// The part for files that come.
pub(super) const COMING: &str = "coming";
/// A file that tries whether there is room.
pub(super) const ROOM: &str = "room";
/// Lets Git pass over the folder.
pub(super) const IGNORE: &str = ".gitignore";

/// A folder in the project for files that go, on the same disk so that moving is one step.
///
/// It stays when the app ends in the middle, and also after a panic. [`Repository::left_behind`] finds it
/// then.
///
/// [`Repository::left_behind`]: crate::Repository::left_behind
#[derive(Debug)]
pub(super) struct Aside {
    top: PathBuf,
    note: Note,
    files: Vec<Taken>,
}

#[derive(Debug)]
struct Taken {
    path: RepoPath,
    /// Where it was.
    place: PathBuf,
    /// Where it is now.
    now: PathBuf,
    /// What it was when it was compared, or nothing before that.
    compared: Option<Metadata>,
}

impl Aside {
    pub(super) fn in_folder(top: &Path, notes: &Path) -> Result<Self, GitError> {
        let note = Note::make(notes, top)?;
        if let Err(error) = fs::create_dir_all(note.folder().join(COMING)) {
            note.end();
            return Err(error.into());
        }
        Ok(Self {
            top: top.to_owned(),
            note,
            files: Vec::new(),
        })
    }

    /// Moves a file or a link here. One that is gone already is no error.
    pub(super) fn take(&mut self, path: &RepoPath) -> Result<(), GitError> {
        let changed = || Problem::ChangedMeanwhile(vec![path.clone()]);
        let place = path.below(&self.top).ok_or_else(changed)?;
        let now = path.below(&self.note.folder().join(FILES));
        let now = now.ok_or_else(changed)?;
        if place.symlink_metadata().is_ok_and(|file| file.is_dir()) {
            return Err(changed().into());
        }
        if let Some(around) = now.parent() {
            fs::create_dir_all(around)?;
        }
        match fs::rename(&place, &now) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                return Err(Problem::OnAnotherDisk(vec![path.clone()]).into());
            }
            moved => moved?,
        }
        self.files.push(Taken {
            path: path.clone(),
            place,
            now,
            compared: None,
        });
        Ok(())
    }

    /// Returns the files that the checkpoint does not have as they are.
    pub(super) fn not_in(&mut self, checkpoint: &impl InCheckpoint) -> Vec<RepoPath> {
        let mut missing = Vec::new();
        for file in &mut self.files {
            // The look at the time comes first, so a change after it shows at the end.
            let compared = file.now.symlink_metadata().ok();
            if checkpoint.holds(&file.place, &file.now) {
                file.compared = compared;
            } else {
                missing.push(file.path.clone());
            }
        }
        missing
    }

    /// Returns the content of a file that is here.
    pub(super) fn content_of(&self, path: &RepoPath) -> Result<Vec<u8>, GitError> {
        let file = self.files.iter().find(|file| file.path == *path);
        let file = file.ok_or_else(|| Problem::ChangedMeanwhile(vec![path.clone()]))?;
        Ok(fs::read(&file.now)?)
    }

    /// Removes the folders that have nothing left in them and stand where a file comes back.
    ///
    /// An empty folder whose name changed only in its case goes too, so that it gets the old name again.
    pub(super) fn remove_empty_folders(&self, back: &[RepoPath]) {
        for path in back {
            let path = path.foreign().raw();
            let folders = path
                .ancestors()
                .skip(1)
                .filter(|folder| !folder.as_os_str().is_empty());
            for folder in folders {
                if true_name(folder, &self.top) != folder {
                    remove_empty(&self.top.join(folder));
                }
            }
            let place = self.top.join(path);
            if place.symlink_metadata().is_ok_and(|file| file.is_dir()) {
                remove_empty(&place);
            }
        }
    }

    /// Tells `git checkout-index` to write into this folder.
    pub(super) fn prefix(&self) -> Result<Word, RequestError> {
        let mut folder = self.note.folder().join(COMING).into_os_string();
        folder.push("/");
        Ok(Word::joined("--prefix=", &Word::path(Path::new(&folder))?))
    }

    /// Writes new content for a file here.
    pub(super) fn bring_content(&self, path: &RepoPath, content: &[u8]) -> Result<(), GitError> {
        let new = path.below(&self.note.folder().join(COMING));
        let new = new.ok_or_else(|| Problem::ChangedMeanwhile(vec![path.clone()]))?;
        Ok(save(&new, content, Access::LikeOtherFiles)?)
    }

    /// Says whether a file is here that comes back.
    pub(super) fn has_brought(&self, path: &RepoPath) -> bool {
        let new = path.below(&self.note.folder().join(COMING));
        new.is_some_and(|new| new.symlink_metadata().is_ok())
    }

    /// Puts a new file to its place, or returns `false` when something is there again.
    ///
    /// Git knows the rights of its files. One with `old_rights` gets those of the file before.
    pub(super) fn put_in_place(&self, path: &RepoPath, old_rights: bool) -> Result<bool, GitError> {
        let new = path.below(&self.note.folder().join(COMING));
        let Some((new, place)) = new.zip(path.below(&self.top)) else {
            return Ok(false);
        };
        if old_rights {
            let Some(file) = self.files.iter().find(|file| file.path == *path) else {
                return Ok(false);
            };
            fs::set_permissions(&new, fs::metadata(&file.now)?.permissions())?;
        }
        match put(&new, &place) {
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                Err(Problem::OnAnotherDisk(vec![path.clone()]).into())
            }
            done => Ok(done?),
        }
    }

    /// Tries whether there is room for so many bytes together with what came already.
    pub(super) fn has_room(&self, bytes: u64) -> bool {
        const PIECE: u32 = 64 * 1024;
        let size = |path: &RepoPath| {
            let file = self
                .note
                .folder()
                .join(path.foreign().raw())
                .symlink_metadata();
            file.map_or(0, |file| file.len())
        };
        let came = OnDisk::at(
            &RepoPath::from_git(COMING.as_bytes()),
            self.note.folder(),
            usize::MAX,
        );
        let came: u64 = came.files().iter().map(size).sum();
        let mut left = bytes.saturating_sub(came).saturating_add(PIECE.into());
        let place = self.note.folder().join(ROOM);
        let has_room = File::create(&place).and_then(|mut file| {
            let piece: Vec<u8> = (0..PIECE).map(|_| 1).collect();
            while left > 0 {
                file.write_all(&piece)?;
                left = left.saturating_sub(PIECE.into());
            }
            file.sync_all()
        });
        drop(fs::remove_file(place));
        has_room.is_ok()
    }

    /// Deletes the files, or puts them back first. When one is in no other place, the folder stays, and
    /// comes back.
    pub(super) fn end(self, puts_back: bool, checkpoint: &impl InCheckpoint) -> Option<PathBuf> {
        let mut is_needed = false;
        // The last one first, because a file can lie where a folder was.
        for file in self.files.iter().rev() {
            if puts_back && put(&file.now, &file.place).unwrap_or(false) {
                continue;
            }
            // A program that had the file open can still have written into it.
            is_needed |= !file.is_as_compared() && !checkpoint.holds(&file.place, &file.now);
        }
        if is_needed {
            return Some(self.note.folder().to_owned());
        }
        // This one step says that everything is done. Deleting can be ended in the middle again.
        let [files, thrown] = [FILES, THROWN].map(|part| self.note.folder().join(part));
        drop(fs::rename(files, thrown));
        self.note.end();
        None
    }
}

impl Taken {
    fn is_as_compared(&self) -> bool {
        let same = |one: &Metadata, other: &Metadata| {
            one.len() == other.len() && one.modified().ok() == other.modified().ok()
        };
        let now = self.now.symlink_metadata().ok();
        self.compared
            .as_ref()
            .zip(now.as_ref())
            .is_some_and(|(before, now)| same(before, now))
    }
}

/// Moves a file to a free place and makes the folders for it, or returns `false` when something is there.
pub(super) fn put(from: &Path, to: &Path) -> io::Result<bool> {
    if let Some(around) = to.parent()
        && fs::create_dir_all(around).is_err()
        && !around.is_dir()
    {
        // A file has the place of a folder.
        return Ok(false);
    }
    match move_to_free_place(from, to) {
        // Nobody saves in our own folder, from which everything here moves.
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}
