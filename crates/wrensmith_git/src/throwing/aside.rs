// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use wrensmith_process::{RequestError, Word};
use wrensmith_project::{Access, save};

use super::InCheckpoint;
use crate::names::RepoPath;
use crate::problem::{GitError, Problem};

/// The part of the folder for files that come.
const COMING: &str = "coming";

/// A folder in the project for files that go, on the same disk so that moving is one step.
#[derive(Debug)]
pub(super) struct Aside {
    top: PathBuf,
    folder: TempDir,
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
    pub(super) fn in_folder(top: &Path) -> io::Result<Self> {
        Ok(Self {
            top: top.to_owned(),
            folder: tempfile::Builder::new()
                .prefix(".wrensmith-thrown-away-")
                .tempdir_in(top)?,
            files: Vec::new(),
        })
    }

    /// Moves a file or a link here. One that is gone already is no error.
    pub(super) fn take(&mut self, path: &RepoPath) -> Result<(), GitError> {
        let changed = || Problem::ChangedMeanwhile(vec![path.clone()]);
        let place = path.below(&self.top).ok_or_else(changed)?;
        let now = path.below(&self.folder.path().join("files"));
        let now = now.ok_or_else(changed)?;
        if place.symlink_metadata().is_ok_and(|file| file.is_dir()) {
            return Err(changed().into());
        }
        if let Some(around) = now.parent() {
            fs::create_dir_all(around)?;
        }
        match fs::rename(&place, &now) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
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
    pub(super) fn remove_empty_folders(&self, back: &[RepoPath]) {
        for place in back.iter().filter_map(|path| path.below(&self.top)) {
            if place.symlink_metadata().is_ok_and(|file| file.is_dir()) {
                remove_empty(&place);
            }
        }
    }

    /// Tells `git checkout-index` to write into this folder.
    pub(super) fn prefix(&self) -> Result<Word, RequestError> {
        let mut folder = self.folder.path().join(COMING).into_os_string();
        folder.push("/");
        Ok(Word::joined("--prefix=", &Word::path(Path::new(&folder))?))
    }

    /// Puts a file that Git wrote here to its place, or returns `false` when something is there again.
    pub(super) fn put_back(&self, path: &RepoPath) -> io::Result<bool> {
        let new = path.below(&self.folder.path().join(COMING));
        let place = path.below(&self.top);
        new.zip(place)
            .map_or(Ok(false), |(new, place)| put(&new, &place))
    }

    /// Puts new content where a file was, or returns `false` when something is there again.
    pub(super) fn put_content(&self, path: &RepoPath, content: &[u8]) -> Result<bool, GitError> {
        let Some(file) = self.files.iter().find(|file| file.path == *path) else {
            return Ok(false);
        };
        let new = self.folder.path().join("new");
        save(&new, content, Access::LikeOtherFiles).map_err(Problem::NotSaved)?;
        fs::set_permissions(&new, fs::metadata(&file.now)?.permissions())?;
        Ok(put(&new, &file.place)?)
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
        is_needed.then(|| self.folder.keep())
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

/// Moves a file or a link to a free place, or returns `false` when there is something.
///
/// A second name for a file and a new link both fail in one step when the place is taken. `rename` would
/// write over it on every system.
fn put(from: &Path, to: &Path) -> io::Result<bool> {
    if let Some(around) = to.parent() {
        // It fails when a file has the place of a folder, and then the next step fails too.
        drop(fs::create_dir_all(around));
    }
    let made = if from.symlink_metadata()?.is_symlink() {
        link_again(from, to)
    } else {
        fs::hard_link(from, to)
    };
    match made {
        Ok(()) => {
            // The file is in its place. What is left here goes with the folder.
            drop(fs::remove_file(from));
            Ok(true)
        }
        Err(_) if to.symlink_metadata().is_ok() => Ok(false),
        // NOTE: our own design; a disk such as exFAT has no second names, and then the look before
        // the move is all there is.
        Err(_) => fs::rename(from, to).map(|()| true),
    }
}

#[cfg(unix)]
fn link_again(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

#[cfg(windows)]
fn link_again(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::fs::{FileTypeExt as _, symlink_dir, symlink_file};
    let target = fs::read_link(from)?;
    if from.symlink_metadata()?.file_type().is_symlink_dir() {
        symlink_dir(target, to)
    } else {
        symlink_file(target, to)
    }
}

/// Removes a folder with all empty ones in it. A file in it keeps it.
fn remove_empty(folder: &Path) {
    if let Ok(entries) = folder.read_dir() {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                remove_empty(&entry.path());
            }
        }
    }
    drop(fs::remove_dir(folder));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_to_a_free_place_only() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let (from, to) = (folder.path().join("from"), folder.path().join("a/b/to"));
        fs::write(&from, "one")?;
        assert!(put(&from, &to)?);
        fs::write(&from, "two")?;
        assert!(!put(&from, &to)?);
        assert!(put(&from, &to.join("below")).is_err());
        assert_eq!(
            (fs::read(&to)?, fs::read(&from)?),
            (b"one".to_vec(), b"two".to_vec())
        );
        Ok(())
    }
}
