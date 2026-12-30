// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Throwing changes away, and leaving what Git is in the middle of. Both need a checkpoint first.

use std::fs;
use std::io;
use std::path::Path;

use wrensmith_project::{Access, save};

use crate::changes::{Choice, ChosenLines, HowMuch};
use crate::commit::check;
use crate::names::{RepoPath, as_pathspecs};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{Change, ChangedFile, FileKind, GoingOn, State, commit_before};

/// Shows that a checkpoint was made, so that thrown away work can come back.
///
/// Make the checkpoint right before, and implement this for a type that only its result can make. With
/// `wrensmith_checkpoint` that is the `Checkpoint` from `Checkpoints::record`, together with the list
/// from `Checkpoints::left_out`:
///
/// ```
/// use std::path::{Path, PathBuf};
/// use wrensmith_git::InCheckpoint;
///
/// /// Only the function that records a checkpoint makes one of these.
/// struct Recorded {
///     project: PathBuf,
///     left_out: Vec<PathBuf>,
/// }
///
/// impl InCheckpoint for Recorded {
///     fn holds(&self, file: &Path) -> bool {
///         let Ok(inside) = file.strip_prefix(&self.project) else {
///             return false;
///         };
///         !self.left_out.iter().any(|left_out| inside.starts_with(left_out))
///     }
/// }
/// # let recorded = Recorded { project: "/game".into(), left_out: vec!["target".into()] };
/// # assert!(recorded.holds(Path::new("/game/src/main.rs")));
/// # assert!(!recorded.holds(Path::new("/game/target/a")) && !recorded.holds(Path::new("/other")));
/// ```
pub trait InCheckpoint {
    /// Says whether the checkpoint has this file as it is now, or knows that there is none. The path is a
    /// full one, below [`Repository::top`].
    fn holds(&self, file: &Path) -> bool;
}

impl Repository {
    /// Throws changes away, so that the files are as in the last commit. A new file is deleted.
    ///
    /// Only the checkpoint brings them back, so ask the person before.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NotInCheckpoint`] when the checkpoint does not have all of the files,
    /// [`Problem::IndexHasMore`] when the index has a version that is nowhere else and `index_can_go` is
    /// not set, or another problem. When a file cannot be written, some of the others can be changed already.
    pub fn throw_away(
        &self,
        what: &[Choice],
        index_can_go: bool,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let state = self.state(watch)?;
        let chosen = check(&state, what, index_can_go)?;
        let of = |is: &dyn Fn(&ChangedFile) -> bool| -> Vec<RepoPath> {
            let files = chosen.iter().map(|(file, _)| *file);
            files
                .filter(|file| is(file))
                .map(|file| file.path.clone())
                .collect()
        };
        let conflicts = of(&|file| matches!(file.change, Change::Conflict(_)));
        if !conflicts.is_empty() {
            return Err(Problem::Conflicts(conflicts).into());
        }
        let others = of(&|file| file.kind == FileKind::Repository);
        if !others.is_empty() {
            return Err(Problem::AnotherRepository(others).into());
        }
        let missing = of(&|file| !self.is_kept(file, checkpoint));
        if !missing.is_empty() {
            return Err(Problem::NotInCheckpoint(missing).into());
        }
        // Everything that can be wrong with the lines shows before the first file changes.
        let mut contents = Vec::new();
        for (file, choice) in &chosen {
            if let Choice::Lines(lines) = choice {
                contents.push((self.place(&file.path)?, self.without_lines(file, lines)?));
            }
        }
        let (mut back, mut gone) = (Vec::new(), Vec::new());
        for (file, choice) in &chosen {
            if matches!(choice, Choice::Lines(_)) {
                continue;
            }
            match &file.change {
                Change::New => gone.push(&file.path),
                Change::OnlyInIndex => {}
                Change::Moved { from } => {
                    gone.push(&file.path);
                    back.push(from.clone());
                }
                _ => back.push(file.path.clone()),
            }
        }
        // A new file can stand where a folder was, so it goes first.
        for path in gone {
            delete(&self.place(path)?)?;
        }
        let known = chosen.iter().filter(|(file, choice)| {
            matches!(choice, Choice::Whole(_))
                && file.index != crate::state::InIndex::Nothing
                && matches!(
                    file.change,
                    Change::New | Change::OnlyInIndex | Change::Moved { .. }
                )
        });
        let known: Vec<RepoPath> = known.map(|(file, _)| file.path.clone()).collect();
        self.reset_in_index(&known, None, watch)?;
        if !back.is_empty() {
            let order = Order::work(&[
                "restore",
                "--source=HEAD",
                "--staged",
                "--worktree",
                "--no-recurse-submodules",
                "--pathspec-from-file=-",
                "--pathspec-file-nul",
            ]);
            let order = order.input(as_pathspecs(&back));
            self.patiently(&order, &watch.without_stop())?;
        }
        for (file, content) in contents {
            save(&file, &content, Access::LikeOtherFiles).map_err(Problem::NotSaved)?;
        }
        Ok(())
    }

    /// Leaves what Git is in the middle of, and goes back to where it was before.
    ///
    /// Changes that were made since then are lost, also those in files that had nothing to do with it, so
    /// this needs a checkpoint of all changed files. Ask the person before.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NothingGoesOn`], [`Problem::NotInCheckpoint`],
    /// [`Problem::WouldOverwrite`] or another problem.
    pub fn leave(&self, checkpoint: &impl InCheckpoint, watch: &Watch<'_>) -> Result<(), GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.ok_or(Problem::NothingGoesOn)?;
        let words: [&'static str; 2] = match going_on {
            GoingOn::Merge => ["merge", "--abort"],
            GoingOn::Rebase { .. } => ["rebase", "--abort"],
            GoingOn::Patches => ["am", "--abort"],
            GoingOn::CherryPick => ["cherry-pick", "--abort"],
            GoingOn::Revert => ["revert", "--abort"],
            GoingOn::Bisect => ["bisect", "reset"],
        };
        // A file that Git does not know stays where it is.
        let known = state.files.iter().filter(|file| {
            file.kind != FileKind::Repository
                && (file.change != Change::New || file.index != crate::state::InIndex::Nothing)
        });
        let missing: Vec<RepoPath> = known
            .filter(|file| !self.is_kept(file, checkpoint))
            .map(|file| file.path.clone())
            .collect();
        if !missing.is_empty() {
            return Err(Problem::NotInCheckpoint(missing).into());
        }
        // All of these write over an ignored file without a word.
        let to = commit_before(self, &going_on, watch)?;
        if let Some(to) = &to {
            let from = self.last(watch)?;
            self.nothing_in_the_way(from.as_ref(), to, None, watch)?;
        }
        self.run_on_files(Order::work(&words), to.as_ref(), &watch.without_stop())?
            .well()?;
        Ok(())
    }

    /// Tells Git that these files with a conflict are solved.
    pub(crate) fn put_solved(
        &self,
        state: &State,
        solved: &[RepoPath],
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let open = |file: &&ChangedFile| matches!(file.change, Change::Conflict(_));
        let (done, open): (Vec<&ChangedFile>, Vec<&ChangedFile>) = state
            .files
            .iter()
            .filter(open)
            .partition(|file| solved.contains(&file.path));
        let mut left: Vec<RepoPath> = open.into_iter().map(|file| file.path.clone()).collect();
        left.extend(crate::commit::with_marks(done.iter().copied(), self.top()));
        if !left.is_empty() {
            return Err(Problem::Conflicts(left).into());
        }
        let entries: Vec<_> = done.into_iter().flat_map(crate::commit::whole).collect();
        self.put_into_index(&entries, None, watch)
    }

    fn is_kept(&self, file: &ChangedFile, checkpoint: &impl InCheckpoint) -> bool {
        // What is gone from the disk cannot be lost there.
        if matches!(file.change, Change::Deleted | Change::OnlyInIndex) {
            return true;
        }
        let path = file.path.below(self.top());
        path.is_some_and(|path| checkpoint.holds(&path))
    }

    fn place(&self, path: &RepoPath) -> Result<std::path::PathBuf, GitError> {
        let gone = || Problem::ChangedMeanwhile(vec![path.clone()]);
        let place = path.below(self.top()).ok_or_else(gone)?;
        // A folder on the way can be a link by now, and then the file lies somewhere else.
        let mut above = place.parent();
        while let Some(folder) = above.filter(|folder| *folder != self.top()) {
            if folder
                .symlink_metadata()
                .is_ok_and(|folder| !folder.is_dir())
            {
                return Err(gone().into());
            }
            above = folder.parent();
        }
        Ok(place)
    }

    /// Returns what a file is without the chosen lines.
    fn without_lines(&self, file: &ChangedFile, lines: &ChosenLines) -> Result<Vec<u8>, GitError> {
        if lines.all() == HowMuch::Nothing {
            return Err(Problem::NothingChosen.into());
        }
        if lines.changes().new.is_none() {
            return Err(Problem::OnlyWhole(vec![file.path.clone()]).into());
        }
        let place = self.place(&file.path)?;
        if !place.symlink_metadata()?.is_file() {
            return Err(Problem::ChangedMeanwhile(vec![file.path.clone()]).into());
        }
        let content = lines.taken_from(&fs::read(&place)?);
        content.ok_or_else(|| Problem::ChangedMeanwhile(vec![file.path.clone()]).into())
    }
}

/// Deletes a file or a link, and never a folder.
fn delete(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}
