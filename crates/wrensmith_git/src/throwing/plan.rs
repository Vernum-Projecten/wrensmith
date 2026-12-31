// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::changes::{Choice, ChosenLines, HowMuch};
use crate::commit::check;
use crate::names::{CommitId, RepoPath};
use crate::on_disk::{OnDisk, is_same_name};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::Watch;
use crate::state::{Change, ChangedFile, FileKind, InIndex};

/// Changes to throw away, with everything that goes. Show it to the person, and give it to
/// [`Repository::throw_away`] after a yes.
#[derive(Clone, Debug)]
pub struct ToThrowAway {
    choices: Vec<Choice>,
    index_can_go: bool,
    /// In the order of their paths.
    goes: Vec<RepoPath>,
    comes_back: Vec<RepoPath>,
}

impl ToThrowAway {
    /// Returns every file that is deleted or gets other content, also ones that nobody chose. When `level`
    /// comes back as a file and is a folder now, all files in it go.
    #[must_use]
    pub fn goes(&self) -> &[RepoPath] {
        &self.goes
    }

    /// Returns the files that come back whole from the last commit.
    #[must_use]
    pub fn comes_back(&self) -> &[RepoPath] {
        &self.comes_back
    }

    pub(super) fn choices(&self) -> &[Choice] {
        &self.choices
    }

    pub(super) const fn index_can_go(&self) -> bool {
        self.index_can_go
    }

    pub(super) fn names(&self, path: &RepoPath) -> bool {
        self.goes.binary_search(path).is_ok()
    }
}

/// What goes and what comes when changes are thrown away.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// What stands where something changes, by its name on the disk.
    pub(super) leaving: BTreeSet<RepoPath>,
    /// Files that only the index has to forget.
    pub(super) known: Vec<RepoPath>,
    /// Files that come back from the last commit.
    pub(super) back: Vec<RepoPath>,
    /// Their contents in the last commit.
    before: BTreeMap<RepoPath, CommitId>,
    pub(super) contents: Vec<NewLines>,
}

/// A file with some of its lines thrown away.
#[derive(Debug)]
pub(super) struct NewLines {
    pub(super) path: RepoPath,
    pub(super) old: Vec<u8>,
    pub(super) new: Vec<u8>,
}

impl Plan {
    /// Returns every file that is not the same afterwards.
    pub(super) fn goes(&self) -> impl Iterator<Item = &RepoPath> {
        self.leaving.iter()
    }

    pub(super) fn all(&self) -> impl Iterator<Item = &RepoPath> {
        self.leaving.iter().chain(&self.back)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.leaving.is_empty() && self.known.is_empty() && self.back.is_empty()
    }

    /// Splits it into the files that say how Git treats others, and the rest.
    pub(super) fn with_attributes_first(mut self, top: &Path) -> (Self, Self) {
        let is_first = |path: &RepoPath| {
            let mut parts = path.foreign().raw().iter();
            parts.any(|part| part.eq_ignore_ascii_case(".gitattributes"))
        };
        let mut first = Self {
            before: self.before.clone(),
            back: self.back.extract_if(.., |path| is_first(path)).collect(),
            contents: self
                .contents
                .extract_if(.., |lines| is_first(&lines.path))
                .collect(),
            ..Self::default()
        };
        // A file can have the place of the folder that one of them comes back to.
        let in_the_way: BTreeSet<RepoPath> = first
            .back
            .iter()
            .flat_map(|path| OnDisk::at(path, top, usize::MAX).files())
            .collect();
        let goes_first = |path: &RepoPath| is_first(path) || in_the_way.contains(path);
        first.leaving = self
            .leaving
            .extract_if(.., |path| goes_first(path))
            .collect();
        first.known = self.known.extract_if(.., |path| goes_first(path)).collect();
        (first, self)
    }

    /// Returns the numbers of the contents that come back, one in each line.
    pub(super) fn contents_of_git(&self) -> Vec<u8> {
        self.back
            .iter()
            .filter_map(|path| self.before.get(path))
            .flat_map(|id| format!("{id}\n").into_bytes())
            .collect()
    }
}

impl Repository {
    /// Finds out what goes when changes are thrown away. It changes nothing.
    ///
    /// `index_can_go` says that a version may go that only the index has.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::IndexHasMore`] when the index has such a version, [`Problem::Conflicts`],
    /// [`Problem::AnotherRepository`], [`Problem::ChangedMeanwhile`] or another problem.
    pub fn to_throw_away(
        &self,
        what: Vec<Choice>,
        index_can_go: bool,
        watch: &Watch<'_>,
    ) -> Result<ToThrowAway, GitError> {
        let plan = self.plan(&what, index_can_go, watch)?;
        Ok(ToThrowAway {
            goes: plan.goes().cloned().collect(),
            comes_back: plan.back,
            choices: what,
            index_can_go,
        })
    }

    pub(super) fn plan(
        &self,
        what: &[Choice],
        index_can_go: bool,
        watch: &Watch<'_>,
    ) -> Result<Plan, GitError> {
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
        // Without a merge or the like it comes from a stash, which Git keeps, and nothing can be left.
        if !conflicts.is_empty() && state.going_on.is_some() {
            return Err(Problem::Conflicts(conflicts).into());
        }
        let others = of(&|file| file.kind == FileKind::Repository);
        if !others.is_empty() {
            return Err(Problem::AnotherRepository(others).into());
        }
        let mut plan = Plan::default();
        let mut gone = Vec::new();
        for (file, choice) in &chosen {
            if let Choice::Lines(lines) = choice {
                let lines = self.without_lines(file, lines)?;
                gone.push(lines.path.clone());
                plan.contents.push(lines);
                continue;
            }
            let mut comes_back = |path: &RepoPath| {
                plan.back.push(path.clone());
                let before = file.before.clone().map(|before| (path.clone(), before));
                plan.before.extend(before);
            };
            let is_new = match &file.change {
                Change::New | Change::OnlyInIndex => true,
                Change::Conflict(_) if file.before.is_none() => true,
                Change::Moved { from } => {
                    comes_back(from);
                    true
                }
                _ => {
                    comes_back(&file.path);
                    false
                }
            };
            if is_new && file.change != Change::OnlyInIndex {
                gone.push(file.path.clone());
            }
            let is_open = matches!(file.change, Change::Conflict(_));
            if is_new && (is_open || file.index != InIndex::Nothing) {
                plan.known.push(file.path.clone());
            }
        }
        // What stands there goes. That can be another file than the one that comes back.
        for path in &gone {
            match OnDisk::at(path, self.top(), 1) {
                OnDisk::Nothing => {}
                OnDisk::File(file) if is_same_name(file.foreign().raw(), path.foreign().raw()) => {
                    plan.leaving.insert(file);
                }
                // A folder came there, or one on the way is a link now and leads somewhere else.
                _ => return Err(Problem::ChangedMeanwhile(vec![path.clone()]).into()),
            }
        }
        for path in &plan.back {
            plan.leaving
                .extend(OnDisk::at(path, self.top(), usize::MAX).files());
        }
        Ok(plan)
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
        // The disk can have the name in another case.
        let path = match OnDisk::at(&path, self.top(), 1) {
            OnDisk::File(file) => file,
            _ => path,
        };
        Ok(NewLines { path, old, new })
    }
}
