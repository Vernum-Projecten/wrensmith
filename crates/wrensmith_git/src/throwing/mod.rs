// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Throwing changes away, and leaving what Git is in the middle of. Both need a checkpoint first.
//!
//! `aside` keeps the files that go, until everything is done.

mod aside;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use self::aside::Aside;

use crate::changes::{Choice, ChosenLines, HowMuch};
use crate::commit::check;
use crate::names::RepoPath;
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{Change, ChangedFile, FileKind, GoingOn, InIndex, State, commit_before};

/// Shows that a checkpoint was made, so that thrown away work can come back.
///
/// Files are compared with it before they go. Make the checkpoint right before, and implement this for a type that only its result can make. With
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
///     /// `Checkpoints::file` with the id of the checkpoint.
///     earlier: fn(&Path) -> Option<Vec<u8>>,
/// }
///
/// impl InCheckpoint for Recorded {
///     fn holds(&self, file: &Path, now: &Path) -> bool {
///         let Ok(inside) = file.strip_prefix(&self.project) else {
///             return false;
///         };
///         let is_left_out = self.left_out.iter().any(|left_out| inside.starts_with(left_out));
///         !is_left_out && std::fs::read(now).ok() == (self.earlier)(inside)
///     }
/// }
/// # let recorded = Recorded {
/// #     project: "/game".into(),
/// #     left_out: vec!["target".into()],
/// #     earlier: |_| None,
/// # };
/// # let gone = Path::new("/no such file");
/// # assert!(recorded.holds(Path::new("/game/src/main.rs"), gone));
/// # assert!(!recorded.holds(Path::new("/game/target/a"), gone));
/// # assert!(!recorded.holds(Path::new("/other"), gone));
/// ```
pub trait InCheckpoint {
    /// Says whether the checkpoint has for this file what lies at `now`. Compare the content, or the target
    /// of a link.
    ///
    /// `file` is a full path below [`Repository::top`]. `now` is the same, or where the file was moved
    /// to for a moment, so that nobody else changes it.
    fn holds(&self, file: &Path, now: &Path) -> bool;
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
    /// not set, or another problem. With [`Problem::ChangedMeanwhile`] these files were written in the
    /// meantime and stay so, and some of the others can be changed already.
    /// [`Problem::KeptElsewhere`] names a folder with what somebody wrote at the last moment.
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
        let (mut back, mut gone, mut contents) = (Vec::new(), Vec::new(), Vec::new());
        for (file, choice) in &chosen {
            match (choice, &file.change) {
                (Choice::Lines(lines), _) => contents.push(self.without_lines(file, lines)?),
                (_, Change::New) => gone.push(file.path.clone()),
                (_, Change::OnlyInIndex) => {}
                (_, Change::Moved { from }) => {
                    gone.push(file.path.clone());
                    back.push(from.clone());
                }
                _ => back.push(file.path.clone()),
            }
        }
        // What stands there goes. That can be another file than the one that comes back.
        let mut leaving = BTreeSet::new();
        for path in gone.iter().chain(contents.iter().map(|lines| &lines.path)) {
            match OnDisk::at(path, self.top(), 1) {
                OnDisk::Nothing => {}
                OnDisk::File(file) if file == *path => {
                    leaving.insert(file);
                }
                // A folder came there, or one on the way is a link now and leads somewhere else.
                _ => return Err(Problem::ChangedMeanwhile(vec![path.clone()]).into()),
            }
        }
        for path in &back {
            leaving.extend(OnDisk::at(path, self.top(), usize::MAX).files());
        }
        self.all_kept(&leaving, checkpoint)?;
        let known = chosen.iter().filter(|(file, choice)| {
            matches!(choice, Choice::Whole(_))
                && file.index != InIndex::Nothing
                && matches!(
                    file.change,
                    Change::New | Change::OnlyInIndex | Change::Moved { .. }
                )
        });
        let known: Vec<RepoPath> = known.map(|(file, _)| file.path.clone()).collect();

        // Moving takes a file in one step with whatever is in it, and only then it is compared. Everything
        // new comes to a free place only, so nobody loses what they write in the meantime.
        let mut aside = Aside::in_folder(self.top())?;
        let exchange = Exchange {
            leaving: &leaving,
            known: &known,
            back: &back,
            contents: &contents,
        };
        let done = self.exchange(&exchange, &mut aside, checkpoint, &watch.without_stop());
        let kept = aside.end(done.is_err(), checkpoint);
        match (done, kept) {
            (_, Some(folder)) => Err(Problem::KeptElsewhere(folder).into()),
            (done, None) => done,
        }
    }

    fn exchange(
        &self,
        what: &Exchange<'_>,
        aside: &mut Aside,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        for path in what.leaving {
            aside.take(path)?;
        }
        let mut changed = aside.not_in(checkpoint);
        for lines in what.contents {
            if aside.content_of(&lines.path)? != lines.old {
                changed.push(lines.path.clone());
            }
        }
        if !changed.is_empty() {
            return Err(Problem::ChangedMeanwhile(changed).into());
        }
        aside.remove_empty_folders(what.back);
        let paths: Vec<RepoPath> = what.known.iter().chain(what.back).cloned().collect();
        self.reset_in_index(&paths, None, watch)?;
        if !what.back.is_empty() {
            let mut names = Vec::new();
            for path in what.back {
                names.extend(path.to_git());
                names.push(0);
            }
            // Git fills a file bit by bit, so it does that in our folder. `git restore` writes over
            // everything. https://git-scm.com/docs/git-checkout-index
            let order = Order::work(&["checkout-index", "-z", "--stdin"]);
            let order = order.word(aside.prefix()?).input(names);
            self.run(order, watch)?.well()?;
        }
        let mut taken = Vec::new();
        for path in what.back {
            if !aside.put_back(path)? {
                taken.push(path.clone());
            }
        }
        if !what.back.is_empty() {
            // Now Git knows the time and size of these files, and reads them only once. It says with a
            // failure that others have changes.
            let order = Order::work(&["update-index", "-q", "--refresh"]);
            drop(self.run(order, watch)?);
        }
        for lines in what.contents {
            if !aside.put_content(&lines.path, &lines.new)? {
                taken.push(lines.path.clone());
            }
        }
        if taken.is_empty() {
            Ok(())
        } else {
            Err(Problem::ChangedMeanwhile(taken).into())
        }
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
        // A file that Git does not know stays where it is. For the others something can stand in their place
        // that Git does not know.
        let mut leaving = BTreeSet::new();
        for file in &state.files {
            if file.kind == FileKind::Repository
                || (file.change == Change::New && file.index == InIndex::Nothing)
            {
                continue;
            }
            leaving.extend(OnDisk::at(&file.path, self.top(), usize::MAX).files());
            if let Change::Moved { from } = &file.change {
                leaving.extend(OnDisk::at(from, self.top(), usize::MAX).files());
            }
        }
        self.all_kept(&leaving, checkpoint)?;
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

    fn all_kept(
        &self,
        files: &BTreeSet<RepoPath>,
        checkpoint: &impl InCheckpoint,
    ) -> Result<(), GitError> {
        let is_inside_git = |path: &&RepoPath| {
            let mut parts = path.foreign().raw().iter();
            parts.any(|part| part.eq_ignore_ascii_case(".git"))
        };
        let others: Vec<RepoPath> = files.iter().filter(is_inside_git).cloned().collect();
        if !others.is_empty() {
            return Err(Problem::AnotherRepository(others).into());
        }
        let is_missing = |path: &&RepoPath| {
            let place = path.below(self.top());
            !place.is_some_and(|place| checkpoint.holds(&place, &place))
        };
        let missing: Vec<RepoPath> = files.iter().filter(is_missing).cloned().collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(Problem::NotInCheckpoint(missing).into())
        }
    }

    /// Returns what a file is without the chosen lines.
    fn without_lines(&self, file: &ChangedFile, lines: &ChosenLines) -> Result<NewLines, GitError> {
        let path = file.path.clone();
        if lines.all() == HowMuch::Nothing {
            return Err(Problem::NothingChosen.into());
        }
        if lines.changes().new.is_none() {
            return Err(Problem::OnlyWhole(vec![path]).into());
        }
        let place = path.below(self.top());
        let place = place.filter(|place| place.symlink_metadata().is_ok_and(|file| file.is_file()));
        let changed = || Problem::ChangedMeanwhile(vec![path.clone()]);
        let old = fs::read(place.ok_or_else(changed)?)?;
        let new = lines.taken_from(&old).ok_or_else(changed)?;
        Ok(NewLines { path, old, new })
    }
}

/// A file with some of its lines thrown away.
struct NewLines {
    path: RepoPath,
    old: Vec<u8>,
    new: Vec<u8>,
}

/// What goes and what comes when changes are thrown away.
struct Exchange<'a> {
    leaving: &'a BTreeSet<RepoPath>,
    /// Files that only the index has to forget.
    known: &'a [RepoPath],
    /// Files that come back from the last commit.
    back: &'a [RepoPath],
    contents: &'a [NewLines],
}
