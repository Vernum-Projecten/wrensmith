// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::InCheckpoint;
use super::leave::{NamedCommit, only_in_index};
use super::picking::picking;
use crate::names::{CommitId, RepoPath};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Done, Order, Watch};
use crate::state::{
    Began, Change, ChangedFile, Expected, GoesOn, GoingOn, Handed, InIndex, LostSteps, OpenStep,
    State, Step, after_an_empty_message, began, hand_over, joined_message, keeps_its_message,
    not_made, present, rebase_list_with, step_waits, still_to_come, what_goes_on,
};

/// How far Git came.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum WentOn {
    /// Everything is done.
    ///
    /// The history leads to no copy of these commits. Show them, so that the person can make a branch for one
    /// that is missed.
    ToTheEnd(Vec<LeftOut>),
    /// The list of the rebase has a stop here, with `break` or `edit`. Nothing is wrong, and the rebase waits
    /// for [`Repository::go_on`].
    Waits,
    /// The next commit has a conflict in these files.
    Conflicts(Vec<RepoPath>),
}

/// A commit that was there before, and has no copy at the end.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct LeftOut {
    /// The commit. Its number still leads to it for some weeks.
    pub commit: NamedCommit,
    /// Why it has no copy.
    pub why: WhyLeftOut,
}

/// Why a commit has no copy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum WhyLeftOut {
    /// The list says so, with `drop`. The person removed it.
    Removed,
    /// The person passed over it just now.
    PassedOver,
    /// Nothing says why. Somebody took its line out of the list, nothing was left of it, or Git lost it.
    Unknown,
}

/// What [`Repository::skip`] does. Show it to the person before.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct ToSkip {
    /// The commit that is not copied or undone. A patch has none.
    pub commit: Option<NamedCommit>,
    /// The files that change or are deleted, in the order of their paths.
    pub files: Vec<RepoPath>,
}

/// What the person says about a step of Git.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepIs {
    /// The history has it, also when only a part of it was wanted or nothing.
    Done,
    /// It is missing, and Git makes it now.
    Missing,
}

/// How Git goes on with the present step.
#[derive(Debug)]
enum Goes {
    /// It ends the step with what the index has.
    On {
        /// Whether the person said so. Git can have lost its message then.
        is_certain: bool,
    },
    /// The step is over, and nobody knows a copy of the commit that the person said to be done.
    Past(Option<CommitId>),
    /// It makes the step once more.
    Again(Step),
}

/// What becomes of the present step when Git goes on.
#[derive(Debug)]
enum Present {
    /// Git ends it, and nobody knows a copy of the commit that the person said to be done.
    Ends(Option<CommitId>),
    /// The person passes over it, with the commit of the step.
    PassedOver(Option<CommitId>),
}

/// Returns the command of Git that goes on.
const fn command_of(going_on: &GoingOn) -> Option<&'static str> {
    match going_on {
        GoingOn::Merge => Some("merge"),
        GoingOn::Rebase { .. } => Some("rebase"),
        GoingOn::Patches => Some("am"),
        GoingOn::CherryPick | GoingOn::MoreToCome { undoes: false, .. } => Some("cherry-pick"),
        GoingOn::Revert | GoingOn::MoreToCome { undoes: true, .. } => Some("revert"),
        GoingOn::Bisect => None,
    }
}

/// A shell gets this with the list of Git behind it, and puts ours in its place.
///
/// <https://git-scm.com/docs/git#Documentation/git.txt-GITSEQUENCEEDITOR>
const PUT_OUR_LIST: &str = "cp \"$WRENSMITH_GIT_LIST\"";

impl Repository {
    /// Goes on with what Git is in the middle of, after the person chose in every file with a conflict.
    ///
    /// `solved` are those files. A merge ends with its commit, and the message of Git. Use
    /// [`Repository::commit`] for another one.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Conflicts`] when a file is not solved, [`Problem::HasMarks`] when one still has the
    /// marks of a conflict and `marks_can_stay` does not allow it, [`Problem::NothingGoesOn`],
    /// [`Problem::WouldOverwrite`], [`Problem::NothingToCommit`] when a copied commit has nothing left
    /// ([`Repository::skip`] passes over it), [`Problem::IsItDone`] and [`Problem::StepsAreLost`] with a
    /// question for the person,
    /// [`Problem::HasChanges`] when changed files stand in the way, or another problem. For [`GoingOn::Bisect`] it returns
    /// [`Problem::GoingOn`], because only `git bisect good` and `git bisect bad` in a terminal go on.
    pub fn go_on(
        &self,
        solved: &[RepoPath],
        marks_can_stay: bool,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let what = command_of(&going_on).ok_or(Problem::GoingOn(going_on))?;
        self.put_solved(&state, solved, marks_can_stay, watch)?;
        // The person can have solved it in a way that leaves nothing of the step.
        let state = if solved.is_empty() {
            state
        } else {
            self.plain_state(false, watch)?
        };
        let goes = match self.began(&state, watch)? {
            Began::Done => Goes::On { is_certain: false },
            Began::Past => {
                self.nothing_waits_for_a_commit(&state, watch)?;
                Goes::Past(None)
            }
            Began::Open(step) => Goes::Again(step),
            Began::Unsure(_, about) => {
                // The person can answer when Git can go on after that, and it does not with other changes.
                if about.waiting.is_empty() {
                    self.nothing_waits_for_a_commit(&state, watch)?;
                }
                return Err(Problem::IsItDone(about).into());
            }
            Began::Lost(lost) => return Err(Problem::StepsAreLost(lost).into()),
        };
        self.go_on_with(&state, what, goes, watch)
    }

    /// Says that a commit has to come first, such as of a file that had a conflict from a stash.
    fn nothing_waits_for_a_commit(&self, state: &State, watch: &Watch<'_>) -> Result<(), GitError> {
        // These go on with no change at all, or would take the changes for those of their step.
        let is_known = match state.going_on {
            Some(GoingOn::MoreToCome { .. } | GoingOn::CherryPick | GoingOn::Revert) => false,
            Some(GoingOn::Rebase { .. }) => true,
            _ => return Ok(()),
        };
        let now = self.plain_state(false, watch)?.files.into_iter();
        let waits: Vec<RepoPath> = now
            .filter(|file| file.index != InIndex::Nothing || is_known && file.is_known())
            .map(|file| file.path)
            .collect();
        if waits.is_empty() {
            return Ok(());
        }
        Err(Problem::HasChanges(waits).into())
    }

    fn began(&self, state: &State, watch: &Watch<'_>) -> Result<Began, GitError> {
        began(self, &state.files, watch)
    }

    /// Goes on after the person said whether the step of [`Problem::IsItDone`] is done. When the answer was
    /// wrong, [`WentOn::ToTheEnd`] names the commit.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::ChangedMeanwhile`] when the question is another one by now, and the problems of
    /// [`Repository::go_on`].
    pub fn go_on_after(
        &self,
        step: &OpenStep,
        answer: StepIs,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let what = command_of(&going_on).ok_or(Problem::GoingOn(going_on))?;
        let Began::Unsure(line, now) = self.began(&state, watch)? else {
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        };
        if now != *step {
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        }
        self.put_solved(&state, &[], false, watch)?;
        let goes = match answer {
            StepIs::Done if !now.waiting.is_empty() => {
                // After `git reset` between several picks, Git does not know any more that a commit is due.
                if matches!(state.going_on, Some(GoingOn::MoreToCome { .. }))
                    && let Some(commit) = &now.commit
                {
                    self.commit_step(commit, line.undoes(), watch)?;
                }
                // Otherwise it makes the commit of the step from what waits.
                Goes::On { is_certain: true }
            }
            StepIs::Done => Goes::Past(now.commit),
            StepIs::Missing => Goes::Again(line),
        };
        if !matches!(goes, Goes::On { .. }) {
            self.nothing_waits_for_a_commit(&state, watch)?;
        }
        self.go_on_with(&state, what, goes, watch)
    }

    /// Goes on after the person saw which steps are lost and does not want to leave. Git makes the steps that
    /// still come, and [`WentOn::ToTheEnd`] names each commit that has no copy then.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::ChangedMeanwhile`] when the lists are others by now, and the problems of
    /// [`Repository::go_on`].
    pub fn go_on_without(&self, lost: &LostSteps, watch: &Watch<'_>) -> Result<WentOn, GitError> {
        let state = self.plain_state(false, watch)?;
        if !matches!(self.began(&state, watch)?, Began::Lost(now) if now == *lost) {
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        }
        self.put_solved(&state, &[], false, watch)?;
        self.go_on_with(&state, "rebase", Goes::On { is_certain: false }, watch)
    }

    fn go_on_with(
        &self,
        state: &State,
        what: &'static str,
        goes: Goes,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        self.person(watch)?;
        let is_apply = self.inside().join("rebase-apply").exists();
        let (how, done) = match goes {
            Goes::On { is_certain } => {
                if matches!(state.going_on, Some(GoingOn::Rebase { .. })) {
                    if let Some(commit) = keeps_its_message(self, &state.files, is_certain, watch)?
                    {
                        self.commit_step(&commit, false, watch)?;
                    }
                    if let Some(message) = joined_message(self, &state.files, is_certain, watch)? {
                        self.commit_joined(message, watch)?;
                    }
                }
                if matches!(state.going_on, Some(GoingOn::CherryPick | GoingOn::Revert))
                    && self.commit_whole_message(watch)?
                    && what_goes_on(self, watch)?.is_none()
                {
                    return Ok(WentOn::ToTheEnd(Vec::new()));
                }
                ("--continue", None)
            }
            // This one asks for a new commit, and has another word when there is none.
            Goes::Past(done) if is_apply => ("--skip", done),
            Goes::Past(done) => ("--continue", done),
            Goes::Again(step) => {
                let mut coming = still_to_come(self);
                coming.extend(step.commit.clone());
                self.nothing_in_the_way_of(&coming, watch)?;
                if let Some(stopped) = self.make_again(state, &step, watch)? {
                    return Ok(stopped);
                }
                ("--continue", None)
            }
        };
        self.move_on(&[what, how], &Present::Ends(done), watch)
    }

    /// Makes a step that Git began and did not end, because Git itself passes over it.
    ///
    /// Something comes back when a conflict stops it.
    fn make_again(
        &self,
        state: &State,
        step: &Step,
        watch: &Watch<'_>,
    ) -> Result<Option<WentOn>, GitError> {
        let without_stop = watch.without_stop();
        if self.inside().join("rebase-apply").exists() {
            // Git has no word for it, but takes everything in the index for the step.
            let commit = step.commit.as_ref().ok_or(Problem::NothingGoesOn)?;
            let order = Order::work(&["cherry-pick", "--no-commit"]).word(commit.word());
            let done = self.run_on_files(order, None, &without_stop)?;
            if done.ended.went_well() {
                return Ok(None);
            }
            return self.why_it_stopped(done, watch).map(Some);
        }
        if matches!(state.going_on, Some(GoingOn::Rebase { .. })) {
            let folder = self.runner().own_folder()?;
            let list = folder.path().join("list");
            fs::write(&list, rebase_list_with(self, step))?;
            let order = Order::work(&["rebase", "--edit-todo"])
                .with("GIT_SEQUENCE_EDITOR", Word::fixed(PUT_OUR_LIST))
                .with("WRENSMITH_GIT_LIST", Word::path(&list)?);
            self.ask(order, &without_stop)?;
            return Ok(None);
        }
        let order = picking(self, step, watch)?;
        let order = order.ok_or_else(|| state.going_on.clone().map(Problem::GoingOn));
        let order = order.map_err(|going_on| going_on.unwrap_or(Problem::NothingGoesOn))?;
        let done = self.run_on_files(order, None, &without_stop)?;
        if !done.ended.went_well() {
            return self.why_it_stopped(done, watch).map(Some);
        }
        // It was the only one.
        let goes_on = what_goes_on(self, &without_stop)?.is_some();
        Ok((!goes_on).then(|| WentOn::ToTheEnd(Vec::new())))
    }

    /// Passes over the present commit of a rebase, or of several that are copied or undone, and goes on.
    ///
    /// Its changes go, also those of the person since then, so this needs a checkpoint of the files that
    /// [`Repository::to_skip`] names. `index_can_go` says that a version may go that only the
    /// index has. When a commit is undone or copied already, this passes over it too.
    /// [`WentOn::ToTheEnd`] names the commit.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NotInCheckpoint`], [`Problem::IndexHasMore`] and the problems of
    /// [`Repository::go_on`]. A merge has nothing to pass over, and is [`Problem::GoingOn`].
    pub fn skip(
        &self,
        index_can_go: bool,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let can_skip = match (&going_on, self.began(&state, watch)?) {
            (GoingOn::Merge, _) | (GoingOn::MoreToCome { .. }, Began::Done) => false,
            (_, Began::Lost(lost)) => return Err(Problem::StepsAreLost(lost).into()),
            // Git stops there without saying more when nothing is left of a commit.
            (GoingOn::MoreToCome { .. }, Began::Unsure(_, about)) => {
                return Err(Problem::IsItDone(about).into());
            }
            _ => true,
        };
        let what = command_of(&going_on).filter(|_| can_skip);
        let what = what.ok_or(Problem::GoingOn(going_on))?;
        only_in_index(&state, index_can_go)?;
        self.all_kept(&self.changed_on_disk(&state), checkpoint)?;
        let present = present(self, watch)?;
        self.let_the_index_go(&state, watch)?;
        self.move_on(&[what, "--skip"], &Present::PassedOver(present), watch)
    }

    /// Finds out what [`Repository::skip`] does. It changes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NothingGoesOn`] or another problem.
    pub fn to_skip(&self, watch: &Watch<'_>) -> Result<ToSkip, GitError> {
        let state = self.plain_state(false, watch)?;
        if state.going_on.is_none() {
            return Err(Problem::NothingGoesOn.into());
        }
        let commit = present(self, watch)?;
        Ok(ToSkip {
            commit: self.named(commit.iter(), watch)?.pop(),
            files: self.changed_on_disk(&state).into_iter().collect(),
        })
    }

    /// Lets Git go on, and says how far it came.
    fn move_on(
        &self,
        words: &[&'static str],
        present: &Present,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        self.nothing_in_the_way_of(&still_to_come(self), watch)?;
        let before = what_goes_on(self, watch)?;
        let ends = matches!(present, Present::Ends(_));
        let handed = hand_over(
            self,
            crate::state::present(self, watch)?.as_ref(),
            ends,
            watch,
        )?;
        let expected = Expected::read(self, matches!(present, Present::PassedOver(_)), watch)?;
        let mut done = self.run_on_files(Order::work(words), None, &watch.without_stop())?;
        let mut stood = None;
        while !done.ended.went_well() {
            // Git has to be at another step each time, so this ends with the list.
            let stands = what_goes_on(self, watch)?;
            if stands == stood || !self.ends_step_with_a_comment(watch)? {
                break;
            }
            stood = stands;
            let order = Order::work(&["rebase", "--continue"]);
            done = self.run_on_files(order, None, &watch.without_stop())?;
        }
        if !done.ended.went_well() {
            return self.why_it_stopped(done, watch);
        }
        let watch = watch.without_stop();
        let kind = |what: &Option<GoingOn>| what.as_ref().map(std::mem::discriminant);
        if kind(&what_goes_on(self, &watch)?) == kind(&before) {
            return Ok(WentOn::Waits);
        }
        let said = format!(
            "{}{}",
            done.words.raw(),
            String::from_utf8_lossy(&done.output)
        );
        self.left_out(&expected, &handed, &said, present, &watch)
            .map(WentOn::ToTheEnd)
    }

    /// Ends a step when Git stopped only because it took the whole message for comments. Says whether it did.
    fn ends_step_with_a_comment(&self, watch: &Watch<'_>) -> Result<bool, GitError> {
        let state = self.plain_state(false, watch)?;
        let is_open = |file: &ChangedFile| matches!(file.change, Change::Conflict(_));
        if !matches!(state.going_on, Some(GoingOn::Rebase { .. }))
            || state.files.iter().any(is_open)
        {
            return Ok(false);
        }
        match after_an_empty_message(self, &state.files, watch)? {
            Some(GoesOn::AsItIs) => {}
            Some(GoesOn::With(message)) => self.commit_joined(message, watch)?,
            None => return Ok(false),
        }
        Ok(true)
    }

    /// Lists the commits that the history has no copy of, after everything is done.
    fn left_out(
        &self,
        expected: &Expected,
        handed: &[Handed],
        said: &str,
        present: &Present,
        watch: &Watch<'_>,
    ) -> Result<Vec<LeftOut>, GitError> {
        let Some(last) = self.last(watch)? else {
            return Ok(Vec::new());
        };
        // Git leaves a commit out when nothing is left of it, and says only this.
        let empty = said.split("dropping ").skip(1);
        let empty = empty.filter_map(|text| CommitId::read(text.get(..last.as_str().len())?));
        let empty: BTreeSet<CommitId> = empty.collect();
        let copies = expected.commits.values().flatten();
        let missing = self.not_in(copies.cloned().collect(), &last, watch)?;
        let has_no_copy = |(old, copy): &(&CommitId, &Option<CommitId>)| match copy {
            Some(copy) => missing.contains(copy),
            None => empty.contains(*old),
        };
        let without = expected.commits.iter().filter(has_no_copy);
        let mut without: BTreeSet<CommitId> = without.map(|(old, _)| old.clone()).collect();
        without.extend(self.joins_without_copy(expected, &last, watch)?);
        without.extend(not_made(self, handed, watch)?);
        let passed_over = match present {
            Present::Ends(said_to_be_done) => {
                without.extend(said_to_be_done.clone());
                None
            }
            Present::PassedOver(commit) => commit.as_ref(),
        };
        // A commit that no list names can be from before the place where the rebase began. Then a branch or a
        // server has it.
        let (listed, others): (Vec<_>, Vec<_>) = without
            .into_iter()
            .partition(|commit| expected.listed.contains(commit));
        let mut found = self.named(listed.iter().chain(passed_over), watch)?;
        if !others.is_empty() {
            let from = others.iter().map(CommitId::word).collect();
            let nobody_has = self.lost(from, &last, None, watch)?.into_iter();
            found.extend(
                nobody_has.filter(|lost| {
                    others.contains(&lost.commit) && passed_over != Some(&lost.commit)
                }),
            );
        }
        let why = |commit: &CommitId| match commit {
            commit if passed_over == Some(commit) => WhyLeftOut::PassedOver,
            commit if expected.dropped.contains(commit) => WhyLeftOut::Removed,
            _ => WhyLeftOut::Unknown,
        };
        Ok(found
            .into_iter()
            .map(|commit| LeftOut {
                why: why(&commit.commit),
                commit,
            })
            .collect())
    }

    /// Lists the commits that joined two branches and have no copy that does. A copy has the author and the
    /// day of the old one.
    fn joins_without_copy(
        &self,
        expected: &Expected,
        last: &CommitId,
        watch: &Watch<'_>,
    ) -> Result<Vec<CommitId>, GitError> {
        let Some(onto) = expected
            .onto
            .as_ref()
            .filter(|_| !expected.joining.is_empty())
        else {
            return Ok(Vec::new());
        };
        let looks_like = |how: &[&'static str], commits: Vec<Word>| {
            let order = Order::look(&["log", "-z", "--no-show-signature", "--date=raw"]);
            let format = if expected.keeps_days {
                "--format=%H %an%n%ae%n%ad"
            } else {
                "--format=%H %B"
            };
            let order = how
                .iter()
                .fold(order.fixed(format), |order, word| order.fixed(word));
            let answer = self.ask(order.words(commits), watch)?;
            let answer = String::from_utf8_lossy(&answer);
            let commits = answer.split('\0').filter_map(|line| line.split_once(' '));
            let commits = commits.filter_map(|(commit, look)| {
                Some((CommitId::read(commit)?, look.trim().to_owned()))
            });
            Ok::<Vec<_>, GitError>(commits.collect())
        };
        let old = looks_like(
            &["--no-walk"],
            expected.joining.iter().map(CommitId::word).collect(),
        )?;
        let now = vec![last.word(), Word::name(&Foreign::from(format!("^{onto}")))?];
        let now = looks_like(&["--merges"], now)?;
        let has_no_copy = |look: &str| !now.iter().any(|(_, now)| now == look);
        let old = old.into_iter().filter(|(_, look)| has_no_copy(look));
        Ok(old.map(|(commit, _)| commit).collect())
    }

    fn why_it_stopped(&self, done: Done, watch: &Watch<'_>) -> Result<WentOn, GitError> {
        // `git commit` inside of it says things in its output, and the letters differ from place to place.
        let output = String::from_utf8_lossy(&done.output);
        let said = format!("{}\n{output}", done.words.raw()).to_lowercase();
        let has = |texts: &[&str]| texts.iter().any(|text| said.contains(text));
        // The third one comes beside other changed files. The last one is that of `git am`, and of a rebase
        // that uses it.
        let is_empty = [
            "is now empty",
            "nothing to commit",
            "nothing added to commit",
            "no changes added to commit",
            "no changes - did you",
        ];
        if has(&is_empty) {
            return Err(GitError::with_words(Problem::NothingToCommit, done.words));
        }
        let state = self.plain_state(false, watch)?;
        let is_open = |file: &ChangedFile| matches!(file.change, Change::Conflict(_));
        // A rebase says these also when Git was ended while it wrote files.
        let in_the_way = [
            "you have unstaged changes",
            "your local changes",
            "you have staged changes",
            "you have uncommitted changes",
            "you must edit all merge conflicts",
        ];
        // Git says this one after every reason, such as a signature that failed.
        let has_no_reason = has(&["could not commit staged changes"]) && !GitError::is_known(&done);
        // The step itself is not in the way of the step, so the words of Git have to say what is wrong.
        let is_of_the_step = has_no_reason && step_waits(self, &state.files, watch)?;
        if (has(&in_the_way) || has_no_reason)
            && !is_of_the_step
            && !state.files.iter().any(is_open)
        {
            let changed = state.files.into_iter();
            let changed = changed.filter(ChangedFile::is_known);
            let changed = changed.map(|file| file.path).collect();
            let problem = Problem::HasChanges(changed);
            return Err(GitError::with_words(problem, done.words));
        }
        let Some(last) = self.last(watch)? else {
            // The first commit of a branch is copied.
            let open = state.files.iter().filter(|file| is_open(file));
            let open: Vec<RepoPath> = open.map(|file| file.path.clone()).collect();
            return if open.is_empty() {
                Err(GitError::after(done))
            } else {
                Ok(WentOn::Conflicts(open))
            };
        };
        self.after_joining(done, last, watch).map(WentOn::Conflicts)
    }

    /// Tells Git that these files with a conflict are solved.
    pub(crate) fn put_solved(
        &self,
        state: &State,
        solved: &[RepoPath],
        marks_can_stay: bool,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let solved: BTreeSet<&RepoPath> = solved.iter().collect();
        let open = |file: &&ChangedFile| matches!(file.change, Change::Conflict(_));
        let (done, open): (Vec<&ChangedFile>, Vec<&ChangedFile>) = state
            .files
            .iter()
            .filter(open)
            .partition(|file| solved.contains(&file.path));
        let left: Vec<RepoPath> = open.into_iter().map(|file| file.path.clone()).collect();
        if !left.is_empty() {
            return Err(Problem::Conflicts(left).into());
        }
        let entries: Vec<_> = done.into_iter().flat_map(crate::commit::whole).collect();
        if !marks_can_stay {
            self.no_marks_with(&entries, watch)?;
        }
        self.put_into_index(&entries, None, watch)
    }
}
