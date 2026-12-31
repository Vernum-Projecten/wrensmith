// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Throwing changes away, and leaving what Git is in the middle of. Both need a checkpoint first.
//!
//! - `plan`: what goes and what comes back, for the question to the person
//! - `aside`: keeps the files that go, until everything is done
//! - `note`: remembers our folders in the data of the app, and locks them
//! - `left`: what is still there after the app was ended in the middle
//! - `leave`: leaving a merge, a rebase and the like
//! - `going_on`: going on with one, or passing over a commit
//! - `picking`: the command that makes a commit again after Git was ended

mod aside;
mod at_once;
mod going_on;
mod leave;
mod left;
mod note;
mod picking;
mod plan;

use std::collections::BTreeSet;
use std::path::Path;

use self::aside::Aside;
pub use self::going_on::{LeftOut, StepIs, ToSkip, WentOn, WhyLeftOut};
pub use self::leave::{Leaving, NamedCommit, ToLeave};
pub use self::left::{LeftBehind, LeftState};
use self::plan::Plan;
pub use self::plan::ToThrowAway;
use crate::index::PrivateIndex;
use crate::names::RepoPath;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};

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
    /// Only the checkpoint brings them back. Ask the person before, with the files that
    /// [`ToThrowAway::goes`] names.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NotInCheckpoint`] when the checkpoint does not have all of the files, or another
    /// problem. With [`Problem::ChangedMeanwhile`] these files were written in the meantime and stay so,
    /// and some of the others can be changed already. Files with the name `.gitattributes` go first, and
    /// they can be done when another problem comes with the others. [`Problem::KeptElsewhere`] names a folder with what
    /// somebody wrote at the last moment.
    pub fn throw_away(
        &self,
        what: &ToThrowAway,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let plan = self.plan(what.choices(), what.index_can_go(), watch)?;
        // The person agreed to the files of the question, and to no others.
        let unseen: Vec<RepoPath> = plan
            .goes()
            .filter(|path| !what.names(path))
            .cloned()
            .collect();
        if !unseen.is_empty() {
            return Err(Problem::ChangedMeanwhile(unseen).into());
        }
        let far: BTreeSet<RepoPath> = plan
            .all()
            .filter(|path| self.is_far(path))
            .cloned()
            .collect();
        if !far.is_empty() {
            return Err(Problem::OnAnotherDisk(far.into_iter().collect()).into());
        }
        self.all_kept(&plan.leaving, checkpoint)?;

        let _unfinished = self.runner().begin()?;
        let watch = watch.without_stop();
        // They say which filter the others need, and Git reads them where they are.
        let (attributes, others) = plan.with_attributes_first(self.top());
        for part in [attributes, others] {
            if !part.is_empty() {
                self.throw_away_together(&part, checkpoint, &watch)?;
            }
        }
        Ok(())
    }

    fn throw_away_together(
        &self,
        plan: &Plan,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let mut aside = Aside::in_folder(self.top(), self.runner().notes())?;
        let done = self
            .bring(plan, &aside, watch)
            .and_then(|()| self.exchange(plan, &mut aside, checkpoint, watch));
        // Git names a full disk only now and then.
        let done = match done {
            Err(error) if matches!(error.problem(), Problem::Other | Problem::Locked) => {
                let has_room = self.has_room(plan, &aside, watch)?;
                Err(if has_room {
                    error
                } else {
                    GitError::with_words(Problem::DiskFull, error.words().clone())
                })
            }
            done => done,
        };
        match (aside.end(done.is_err(), checkpoint), done) {
            (Some(folder), _) => Err(Problem::KeptElsewhere(folder).into()),
            (None, done) => done,
        }
    }

    /// Writes everything that comes back into our folder. A full disk or a filter that fails shows here,
    /// before any file of the person moves.
    fn bring(&self, plan: &Plan, aside: &Aside, watch: &Watch<'_>) -> Result<(), GitError> {
        for lines in &plan.contents {
            aside.bring_content(&lines.path, &lines.new)?;
        }
        if plan.back.is_empty() {
            return Ok(());
        }
        let index = PrivateIndex::copy_of(self)?;
        self.reset_in_index(&plan.back, Some(&index), watch)?;
        let mut names = Vec::new();
        for path in &plan.back {
            names.extend(path.to_git());
            names.push(0);
        }
        // Git fills a file bit by bit, so it does that in our folder. `git restore` writes over
        // everything. https://git-scm.com/docs/git-checkout-index
        let order = Order::work(&["checkout-index", "-z", "--stdin"]);
        let order = order.word(aside.prefix()?).input(names);
        let done = self.run(order.with_index(index.file())?, watch)?;
        if done.ended.went_well() && plan.back.iter().all(|path| aside.has_brought(path)) {
            Ok(())
        } else {
            Err(GitError::after(done))
        }
    }

    /// Lets the files change places.
    ///
    /// Moving takes a file in one step with whatever is in it, and only then it is compared. Everything new
    /// comes to a free place only, so nobody loses what they write in the meantime.
    fn exchange(
        &self,
        plan: &Plan,
        aside: &mut Aside,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let lines = plan.contents.iter().map(|lines| &lines.path);
        let coming = plan.back.iter().chain(lines);
        let coming = coming.map(|path| path.foreign().raw().as_path()).collect();
        aside.take_all(&plan.leaving, &coming)?;
        let mut changed = aside.not_in(checkpoint);
        for lines in &plan.contents {
            if aside.content_of(&lines.path)? != lines.old {
                changed.push(lines.path.clone());
            }
        }
        if !changed.is_empty() {
            return Err(Problem::ChangedMeanwhile(changed).into());
        }
        aside.remove_empty_folders(&plan.back);
        let paths: Vec<RepoPath> = plan.known.iter().chain(&plan.back).cloned().collect();
        self.reset_in_index(&paths, None, watch)?;
        let whole = plan.back.iter().map(|path| (path, false));
        let lines = plan.contents.iter().map(|lines| (&lines.path, true));
        let taken = aside.put_all(&whole.chain(lines).collect::<Vec<_>>())?;
        if !plan.back.is_empty() {
            self.refresh_index(watch)?;
        }
        if taken.is_empty() {
            Ok(())
        } else {
            Err(Problem::ChangedMeanwhile(taken).into())
        }
    }

    /// Tries whether what is still missing has room on the disk.
    fn has_room(&self, plan: &Plan, aside: &Aside, watch: &Watch<'_>) -> Result<bool, GitError> {
        let order = Order::look(&["cat-file", "--batch-check=%(objectsize)"]);
        let sizes = self.ask(order.input(plan.contents_of_git()), watch)?;
        let sizes = String::from_utf8_lossy(&sizes);
        let sizes = sizes.lines().filter_map(|size| size.parse::<u64>().ok());
        let lines = plan
            .contents
            .iter()
            .map(|lines| u64::try_from(lines.new.len()).unwrap_or(u64::MAX));
        let index = self
            .inside()
            .join("index")
            .metadata()
            .map_or(0, |index| index.len());
        let all = sizes.chain(lines).fold(index, u64::saturating_add);
        Ok(aside.has_room(all))
    }

    /// Says whether a file lies on another disk than the first folder, where moving is not one step.
    #[cfg(unix)]
    fn is_far(&self, path: &RepoPath) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        let disk = |place: &Path| place.symlink_metadata().ok().map(|place| place.dev());
        let place = path.below(self.top());
        // Of a file that is gone, the nearest folder counts.
        let near = place
            .as_deref()
            .and_then(|place| place.ancestors().find_map(disk));
        near != disk(self.top())
    }

    /// On Windows a folder on another disk is a kind of link, and nothing is thrown away behind one.
    #[cfg(windows)]
    #[expect(clippy::unused_self, reason = "the other systems need it")]
    const fn is_far(&self, _path: &RepoPath) -> bool {
        false
    }

    fn all_kept(
        &self,
        files: &BTreeSet<RepoPath>,
        checkpoint: &impl InCheckpoint,
    ) -> Result<(), GitError> {
        let is_inside_git = |path: &&RepoPath| path.is_inside_git();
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
}
