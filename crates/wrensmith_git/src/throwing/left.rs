// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::PathBuf;

use wrensmith_project::move_to_free_place;

use super::aside::FILES;
use super::note::{Note, files_in};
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
}

impl Repository {
    /// Puts files back that the app was throwing away when it was ended.
    ///
    /// Each one moves in one step, to a free place only. It returns the files whose place is taken. Those
    /// stay in the folder, and [`State::left_behind`](crate::State::left_behind) goes on naming them.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Locked`] when another window does it already, and another problem when a file
    /// cannot be moved. It is still in the folder then, and the others can be back.
    pub fn put_back(
        &self,
        left: &LeftBehind,
        watch: &Watch<'_>,
    ) -> Result<Vec<RepoPath>, GitError> {
        let gone = || Problem::ChangedMeanwhile(left.files.clone());
        let name = left.folder.file_name().ok_or_else(gone)?;
        let note = Note::of(self.runner().notes(), self.top(), name)?.ok_or_else(gone)?;
        if note.folder() != left.folder || self.knows_a_file_in(&note, watch)? {
            return Err(gone().into());
        }
        let (mut taken, mut problem) = (Vec::new(), None);
        for path in files_in(note.folder()) {
            match self.put_one_back(&path, &note) {
                Ok(true) => {}
                Ok(false) => taken.push(path),
                Err(error) => problem = problem.or(Some(error)),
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

    /// Finds the files in our folders that nobody works with any more. A folder without files goes.
    pub(crate) fn left_behind(&self, watch: &Watch<'_>) -> Result<Vec<LeftBehind>, GitError> {
        let mut found = Vec::new();
        for note in Note::all(self.runner().notes(), self.top()) {
            if self.knows_a_file_in(&note, watch)? {
                continue;
            }
            let files = files_in(note.folder());
            if files.is_empty() {
                note.end();
            } else {
                let folder = note.folder().to_owned();
                found.push(LeftBehind { folder, files });
            }
        }
        found.sort_by(|one, other| one.folder.cmp(&other.folder));
        Ok(found)
    }

    /// Says whether Git has a file of this folder. Then it came with a commit and is an ordinary one.
    fn knows_a_file_in(&self, note: &Note, watch: &Watch<'_>) -> Result<bool, GitError> {
        let known = as_paths(&self.ask(Order::look(&["ls-files", "-z"]), watch)?);
        let mut known = known.iter().filter_map(|path| path.below(self.top()));
        Ok(known.any(|file| file.starts_with(note.folder())))
    }
}
