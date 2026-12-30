// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs::{self, File, Metadata};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use wrensmith_process::{RequestError, Word};
use wrensmith_project::{Access, move_to_free_place, save};

use super::InCheckpoint;
use super::at_once::{side_by_side, whole_folders};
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
    /// The folders that came here as a whole.
    folders: Vec<PathBuf>,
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
            folders: Vec::new(),
        })
    }

    /// Moves files and links here. One that is gone already is no error. Afterwards, those in `coming` come.
    pub(super) fn take_all(
        &mut self,
        paths: &BTreeSet<RepoPath>,
        coming: &BTreeSet<&Path>,
    ) -> Result<(), GitError> {
        let going = paths.iter().map(|path| path.foreign().raw().as_path());
        let for_good: BTreeSet<&Path> = going.filter(|path| !coming.contains(path)).collect();
        for folder in whole_folders(&self.top, &for_good, coming) {
            self.take_whole(folder, &for_good)?;
        }
        let together = self.files.iter().map(|file| file.path.clone());
        let together: BTreeSet<RepoPath> = together.collect();
        let rest: Vec<&RepoPath> = paths
            .iter()
            .filter(|path| !together.contains(*path))
            .collect();
        let mut failed = None;
        for taken in side_by_side(&rest, |path| self.take(path)) {
            match taken {
                Ok(taken) => self.files.extend(taken),
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Moves a whole folder here. A file in it that is not in `for_good` goes back.
    fn take_whole(&mut self, folder: PathBuf, for_good: &BTreeSet<&Path>) -> Result<(), GitError> {
        let files = self.take_folder(&folder)?;
        let (ours, others): (Vec<RepoPath>, Vec<RepoPath>) = files
            .into_iter()
            .partition(|path| for_good.contains(path.foreign().raw().as_path()));
        if others.is_empty() && !ours.is_empty() {
            self.folders.push(folder);
        }
        for path in &ours {
            self.files.push(self.taken(path)?);
        }
        let mut stay = Vec::new();
        // Somebody made these in the last moment.
        for path in others {
            if let Some(file) = self.put_back(&path)? {
                self.files.push(file);
                stay.push(path);
            }
        }
        if stay.is_empty() {
            Ok(())
        } else {
            Err(Problem::ChangedMeanwhile(stay).into())
        }
    }

    /// Moves a whole folder here and returns what is in it. When it cannot move, nothing is.
    fn take_folder(&self, folder: &Path) -> Result<Vec<RepoPath>, GitError> {
        let now = self.note.folder().join(FILES).join(folder);
        if let Some(around) = now.parent() {
            fs::create_dir_all(around)?;
        }
        // On Windows a program that has a file in it open keeps it. Then the files move one by one.
        if fs::rename(self.top.join(folder), &now).is_err() {
            return Ok(Vec::new());
        }
        let folder = RepoPath::from_git(folder.as_os_str().as_encoded_bytes());
        let files = self.note.folder().join(FILES);
        Ok(OnDisk::at(&folder, &files, usize::MAX).files())
    }

    /// Puts a file back that is none of ours, or returns it when it has to stay here.
    fn put_back(&self, path: &RepoPath) -> Result<Option<Taken>, GitError> {
        let file = self.taken(path)?;
        let is_back = put(&file.now, &file.place).unwrap_or(false);
        Ok((!is_back).then_some(file))
    }

    fn taken(&self, path: &RepoPath) -> Result<Taken, GitError> {
        let changed = || Problem::ChangedMeanwhile(vec![path.clone()]);
        Ok(Taken {
            path: path.clone(),
            place: path.below(&self.top).ok_or_else(changed)?,
            now: path
                .below(&self.note.folder().join(FILES))
                .ok_or_else(changed)?,
            compared: None,
        })
    }

    /// Moves a file or a link here.
    fn take(&self, path: &RepoPath) -> Result<Option<Taken>, GitError> {
        let taken = self.taken(path)?;
        let is_folder = |file: Metadata| file.is_dir();
        if taken.place.symlink_metadata().is_ok_and(is_folder) {
            return Err(Problem::ChangedMeanwhile(vec![path.clone()]).into());
        }
        if let Some(around) = taken.now.parent() {
            fs::create_dir_all(around)?;
        }
        match fs::rename(&taken.place, &taken.now) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
                Err(Problem::OnAnotherDisk(vec![path.clone()]).into())
            }
            moved => Ok(moved.map(|()| Some(taken))?),
        }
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

    /// Puts new files to their places, and returns those where something is there again.
    ///
    /// Git knows the rights of its files. One with `true` gets those of the file before.
    pub(super) fn put_all(&self, files: &[(&RepoPath, bool)]) -> Result<Vec<RepoPath>, GitError> {
        let done = side_by_side(files, |(path, old_rights)| {
            self.put_in_place(path, *old_rights)
        });
        let mut taken = Vec::new();
        for ((path, _), done) in files.iter().zip(done) {
            if !done? {
                taken.push((*path).clone());
            }
        }
        Ok(taken)
    }

    fn put_in_place(&self, path: &RepoPath, old_rights: bool) -> Result<bool, GitError> {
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
        // A folder that goes back as a whole keeps its rights.
        let back = |folder: &&PathBuf| {
            let now = self.note.folder().join(FILES).join(folder);
            puts_back && put(&now, &self.top.join(folder)).unwrap_or(false)
        };
        let back: Vec<&PathBuf> = self.folders.iter().filter(back).collect();
        let is_back = |file: &Taken| {
            let path = file.path.foreign().raw();
            back.iter().any(|folder| path.starts_with(folder))
        };
        // The last one first, because a file can lie where a folder was.
        for file in self.files.iter().rev() {
            if is_back(file) || puts_back && put(&file.now, &file.place).unwrap_or(false) {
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

#[cfg(test)]
mod tests {
    #![expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]

    use super::*;

    #[test]
    fn a_file_of_the_last_moment_stays_when_its_folder_goes()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let [top, notes] = ["top", "notes"].map(|name| folder.path().join(name));
        fs::create_dir_all(top.join("new"))?;
        fs::create_dir_all(&notes)?;
        fs::write(top.join("new/ours"), "ours")?;
        fs::write(top.join("new/late"), "late")?;
        let mut aside = Aside::in_folder(&top, &notes)?;
        aside.take_whole("new".into(), &BTreeSet::from([Path::new("new/ours")]))?;
        assert_eq!(fs::read_to_string(top.join("new/late"))?, "late");
        assert!(!top.join("new/ours").exists());
        assert_eq!(aside.files.len(), 1);
        Ok(())
    }
}
