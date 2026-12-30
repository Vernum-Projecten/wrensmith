// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use wrensmith_process::Word;

use super::InCheckpoint;
use super::aside::{FILES, LOCK, MADE, PREFIX, put};
use crate::names::{CommitId, RepoPath};
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// Files that were on their way out when the app was ended, or into which somebody wrote in the last
/// moment.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct LeftBehind {
    /// The folder in the project that has them now, in its folder `files`. Git ignores it.
    pub folder: PathBuf,
    /// The files, by the names that they had.
    pub files: Vec<RepoPath>,
}

/// Says whether a path lies in a folder of ours, which is no work of the person.
pub(crate) fn is_ours(path: &RepoPath) -> bool {
    let first = path.foreign().raw().iter().next();
    first.is_some_and(|first| first.to_string_lossy().starts_with(PREFIX))
}

/// Finds the folders that nobody works with any more.
pub(crate) fn left_behind(top: &Path) -> Vec<LeftBehind> {
    let entries = top.read_dir().into_iter().flatten().flatten();
    let ours = entries.filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX));
    let folders = ours
        .map(|entry| entry.path())
        .filter(|folder| !is_in_use(folder));
    let found = folders.map(|folder| LeftBehind {
        files: files_in(&folder),
        folder,
    });
    found.filter(|left| !left.files.is_empty()).collect()
}

/// The lock goes away with the program that has it, however it ended.
fn is_in_use(folder: &Path) -> bool {
    let lock = File::open(folder.join(LOCK));
    lock.is_ok_and(|lock| matches!(lock.try_lock(), Err(TryLockError::WouldBlock)))
}

fn files_in(folder: &Path) -> Vec<RepoPath> {
    let files = OnDisk::at(&RepoPath::from_git(FILES.as_bytes()), folder, usize::MAX).files();
    let names = files
        .iter()
        .filter_map(|file| file.foreign().raw().strip_prefix(FILES).ok());
    names
        .map(|name| RepoPath::from_git(name.as_os_str().as_encoded_bytes()))
        .collect()
}

impl Repository {
    /// Puts files back that the app was throwing away when it was ended.
    ///
    /// It returns the files that somebody wrote again in the meantime. Those stay as they are now, and the
    /// older ones stay in the folder. A version that the app itself had put there makes room.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when a file cannot be moved. The others can be back already.
    pub fn put_back(
        &self,
        left: &LeftBehind,
        watch: &Watch<'_>,
    ) -> Result<Vec<RepoPath>, GitError> {
        self.is_really_left(left)?;
        let mut taken = Vec::new();
        for path in files_in(&left.folder) {
            if !self.put_one_back(&path, &left.folder, watch)? {
                taken.push(path);
            }
        }
        if taken.is_empty() {
            fs::remove_dir_all(&left.folder)?;
        }
        Ok(taken)
    }

    /// Deletes such files, because the person wanted that from the start.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NotInCheckpoint`] when the checkpoint does not have them, or another problem.
    pub fn throw_away_the_rest(
        &self,
        left: &LeftBehind,
        checkpoint: &impl InCheckpoint,
    ) -> Result<(), GitError> {
        self.is_really_left(left)?;
        let is_missing = |path: &RepoPath| {
            let places = path
                .below(self.top())
                .zip(path.below(&left.folder.join(FILES)));
            !places.is_some_and(|(place, now)| checkpoint.holds(&place, &now))
        };
        let mut missing = files_in(&left.folder);
        missing.retain(is_missing);
        if missing.is_empty() {
            Ok(fs::remove_dir_all(&left.folder)?)
        } else {
            Err(Problem::NotInCheckpoint(missing).into())
        }
    }

    fn is_really_left(&self, left: &LeftBehind) -> Result<(), GitError> {
        if left_behind(self.top())
            .iter()
            .any(|now| now.folder == left.folder)
        {
            Ok(())
        } else {
            Err(Problem::ChangedMeanwhile(left.files.clone()).into())
        }
    }

    fn put_one_back(
        &self,
        path: &RepoPath,
        folder: &Path,
        watch: &Watch<'_>,
    ) -> Result<bool, GitError> {
        let (Some(place), Some(now)) = (path.below(self.top()), path.below(&folder.join(FILES)))
        else {
            return Ok(false);
        };
        if put(&now, &place).unwrap_or(false) {
            return Ok(true);
        }
        if OnDisk::at(path, self.top(), 1) != OnDisk::File(path.clone()) {
            return Ok(false);
        }
        // The file there can be the one that we had put there. Moving it first shows what it really is.
        let there = folder.join("there");
        fs::rename(&place, &there)?;
        if self
            .came_from_us(path, folder, &there, watch)
            .unwrap_or(false)
            && put(&now, &place)?
        {
            fs::remove_file(&there)?;
            return Ok(true);
        }
        if !put(&there, &place)? {
            // Somebody was faster once more, and both stay in the folder.
            let other = tempfile::Builder::new()
                .prefix("there-")
                .tempdir_in(folder)?
                .keep();
            fs::rename(&there, other.join("file"))?;
        }
        Ok(false)
    }

    /// Says whether a file has the content of the last commit, or the one that we made without some lines.
    fn came_from_us(
        &self,
        path: &RepoPath,
        folder: &Path,
        file: &Path,
        watch: &Watch<'_>,
    ) -> Result<bool, GitError> {
        if !file.symlink_metadata()?.is_file() {
            return Ok(false);
        }
        let content = fs::read(file)?;
        let made = path
            .below(&folder.join(MADE))
            .and_then(|made| fs::read(made).ok());
        if made.is_some_and(|made| made == content) {
            return Ok(true);
        }
        let order = Order::look(&["hash-object", "--stdin"]);
        let order = order
            .word(Word::behind("--path=", path.foreign()))
            .input(content);
        let now = CommitId::read(&self.line(order, watch)?);
        let before = self.commit_at(Word::behind("HEAD:", path.foreign()), watch)?;
        Ok(now.is_some() && now == before)
    }
}
