// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use wrensmith_project::move_to_free_place;

use super::aside::FILES;
use super::note::{Note, files_in, folders_in};
use crate::commit::as_paths;
use crate::names::RepoPath;
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// Files that were on their way out when the app was ended, or into which somebody wrote in the last
/// moment.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct LeftBehind {
    /// The folder in the project that has them now, in its folder `files`. Git ignores it. Show it to the
    /// person, who can look at the files and delete the folder as any other.
    pub folder: PathBuf,
    /// The files, by the names that they had.
    pub files: Vec<RepoPath>,
    /// What the app can do with them.
    pub state: LeftState,
}

/// What the app knows about files that are left behind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LeftState {
    /// [`Repository::put_back`] can bring them back.
    CanComeBack,
    /// A window works with the folder in this moment. Look again after it.
    InUse,
    /// The app does not know whether it made the folder, because its own data has nothing about it. Show the
    /// folder and let the person look. Nothing can be put back from here.
    NotKnown,
}

/// A look by another window is over long before this.
const PATIENCE: Duration = Duration::from_secs(2);

impl Repository {
    /// Puts files back that the app was throwing away when it was ended.
    ///
    /// Each one moves in one step, to a free place only. It returns the files whose place is taken. Those
    /// stay in the folder, and [`State::left_behind`](crate::State::left_behind) goes on naming them.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Locked`] when another window does it already, [`Problem::NotOurFolder`] when the
    /// folder is gone or [`LeftState::NotKnown`], and another problem when a file cannot be moved. It is still in the folder then, and the others can be back.
    pub fn put_back(
        &self,
        left: &LeftBehind,
        watch: &Watch<'_>,
    ) -> Result<Vec<RepoPath>, GitError> {
        let other = || Problem::NotOurFolder(left.folder.clone());
        let name = left.folder.file_name().ok_or_else(other)?;
        if self.top().join(name) != left.folder || has_file_in(&self.known(watch)?, name) {
            return Err(other().into());
        }
        let note = Note::take(self.runner().notes(), self.top(), name, PATIENCE)?;
        let _unfinished = self.runner().begin()?;
        let (mut taken, mut problem) = (Vec::new(), None);
        loop {
            let mut has_moved = false;
            taken.clear();
            for path in files_in(note.folder()) {
                match self.put_one_back(&path, &note) {
                    Ok(true) => has_moved = true,
                    Ok(false) => taken.push(path),
                    Err(error) => problem = problem.or(Some(error)),
                }
            }
            // A second file of macOS shows only when the first one is gone.
            if !has_moved {
                break;
            }
        }
        note.end();
        problem.map_or(Ok(taken), Err)
    }

    fn put_one_back(&self, path: &RepoPath, note: &Note) -> Result<bool, GitError> {
        let now = path.below(&note.folder().join(FILES));
        let Some((now, place)) = now.zip(path.below(self.top())) else {
            return Ok(false);
        };
        // A link on the way can lead out of the project, and counts as something there.
        if path.is_inside_git() || OnDisk::at(path, self.top(), 1) != OnDisk::Nothing {
            return Ok(false);
        }
        if let Some(around) = place.parent() {
            fs::create_dir_all(around)?;
        }
        Ok(move_to_free_place(&now, &place)?)
    }

    /// Finds the files in our folders. A folder of ours without files goes.
    pub(crate) fn left_behind(&self, watch: &Watch<'_>) -> Result<Vec<LeftBehind>, GitError> {
        let names = folders_in(self.top());
        if names.is_empty() {
            return Ok(Vec::new());
        }
        // Git takes its time, so it is asked before any lock.
        let known = self.known(watch)?;
        let mut found = Vec::new();
        for name in names {
            // It came with a commit, and is an ordinary folder.
            if has_file_in(&known, &name) {
                continue;
            }
            let folder = self.top().join(&name);
            let look = Note::look(self.runner().notes(), &name);
            let files = files_in(&folder);
            let state = look.state;
            drop(look);
            if !files.is_empty() {
                found.push(LeftBehind {
                    folder,
                    files,
                    state,
                });
            } else if state == LeftState::CanComeBack
                && let Ok(note) =
                    Note::take(self.runner().notes(), self.top(), &name, Duration::ZERO)
            {
                note.end();
            }
        }
        Ok(found)
    }

    fn known(&self, watch: &Watch<'_>) -> Result<Vec<RepoPath>, GitError> {
        Ok(as_paths(
            &self.ask(Order::look(&["ls-files", "-z"]), watch)?,
        ))
    }
}

/// Says whether Git has a file of a folder in the first one.
fn has_file_in(known: &[RepoPath], name: &OsStr) -> bool {
    known
        .iter()
        .any(|path| path.foreign().raw().starts_with(name))
}
