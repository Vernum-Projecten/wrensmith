// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use wrensmith_process::{Folder, Word};
use wrensmith_project::trust::{GitPlace, GitTree, TrustedGit, both_sides};
use wrensmith_project::{Foreign, readable};

use crate::names::{CommitId, RepoPath};
use crate::problem::{GitError, Problem};
use crate::run::{Done, Order, Runner, Watch};

/// So many times in a row another commit can come first, before the person hears that this does not end.
const TRIES: u32 = 2;

/// The repository of a project that the person trusts.
///
/// Every method starts Git and waits for it, so call them in a background task. Two that change something
/// must not run at the same time. The proof of the person is checked again before each command.
#[derive(Clone, Debug)]
pub struct Repository {
    runner: Arc<Runner>,
    git: TrustedGit,
    place: GitPlace,
    top: PathBuf,
    /// How often in a row another commit came before ours.
    others: Arc<AtomicU32>,
}

impl Repository {
    pub(crate) fn open(runner: Arc<Runner>, git: &TrustedGit) -> Result<Self, GitError> {
        let place = git.place().map_err(Problem::AskAboutTrust)?;
        let place = place.ok_or(Problem::NoRepository)?;
        let top = match place.tree() {
            GitTree::At(top) => top.clone(),
            GitTree::None => return Err(Problem::NoFiles.into()),
            GitTree::InItsSettings => {
                let order = Order::look(&["rev-parse", "--show-toplevel"]);
                let watch = Watch::new(&|_| {}, &|| true);
                let done = runner.run(Folder::project_with_git(git), order, &watch)?;
                if !done.ended.went_well() {
                    return Err(Problem::NoFiles.into());
                }
                let line = done.output.strip_suffix(b"\n").unwrap_or(&done.output);
                RepoPath::from_git(line).foreign().raw().clone()
            }
        };
        Ok(Self {
            runner,
            git: git.clone(),
            place,
            top: readable(&top).into_owned(),
            others: Arc::default(),
        })
    }

    /// Returns the first folder of the repository. The project can lie deeper in it, and then a commit
    /// and a branch hold more than the project.
    #[must_use]
    pub fn top(&self) -> &Path {
        &self.top
    }

    /// Returns the proof that the person trusts what Git starts here.
    #[must_use]
    pub const fn trusted(&self) -> &TrustedGit {
        &self.git
    }

    /// Counts a commit of somebody else that came before ours, and returns what to say.
    pub(crate) fn came_first(&self) -> Problem {
        if self.others.fetch_add(1, Ordering::Relaxed) < TRIES {
            Problem::ChangedMeanwhile(Vec::new())
        } else {
            Problem::OthersKeepCommitting
        }
    }

    pub(crate) fn nobody_came_first(&self) {
        self.others.store(0, Ordering::Relaxed);
    }

    /// Returns the folder that Git calls `GIT_DIR`.
    pub(crate) fn inside(&self) -> &Path {
        self.place.folder()
    }

    /// Returns the folder that all worktrees share.
    pub(crate) fn shared(&self) -> &Path {
        self.place.common()
    }

    pub(crate) fn runner(&self) -> &Runner {
        &self.runner
    }

    /// Runs a command in the first folder of the repository. A failure of Git is in the answer.
    pub(crate) fn run(&self, mut order: Order, watch: &Watch<'_>) -> Result<Done, GitError> {
        if self.top != *readable(self.git.root().folder()) {
            order = order.working_in(&self.top)?;
        }
        self.runner
            .run(Folder::project_with_git(&self.git), order, watch)
    }

    /// Runs a command that writes files, commits or joins. It can lead to the commit `to`.
    ///
    /// Such a command can ask each submodule what changed there, and then the settings of that repository
    /// start programs. `diff.ignoreSubmodules` is weaker than `ignore` in the file `.gitmodules`, and only
    /// a setting with the same name is stronger.
    /// <https://git-scm.com/docs/gitmodules#Documentation/gitmodules.txt-submoduleltnamegtignore>
    pub(crate) fn run_on_files(
        &self,
        order: Order,
        to: Option<&CommitId>,
        watch: &Watch<'_>,
    ) -> Result<Done, GitError> {
        let mut names = BTreeSet::new();
        let mut lists = vec![Word::fixed(":.gitmodules")];
        // Git takes the file, and the one in the index when there is no file.
        let file = self.top.join(".gitmodules");
        if file.symlink_metadata().is_ok() {
            // With a conflict in it, the index has the version of each side.
            // https://git-scm.com/docs/gitrevisions#Documentation/gitrevisions.txt-emltngtltpathgtemegem0READMEememREADMEem
            let sides = [":2:.gitmodules", ":3:.gitmodules"].map(Word::fixed);
            let mut has_sides = false;
            for side in sides {
                has_sides |= self.commit_at(side.clone(), watch)?.is_some();
                lists.push(side);
            }
            let list = match fs::read(file) {
                Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
                list => list?,
            };
            match self.submodules_in(list, watch) {
                Err(error) if has_sides && matches!(error.problem(), Problem::OddModules) => {}
                found => names.extend(found?),
            }
        }
        let of_commit = to
            .map(|commit| Word::name(&Foreign::<String>::from(format!("{commit}:.gitmodules"))))
            .transpose()?;
        lists.extend(of_commit);
        for list in lists {
            if let Some(content) = self.commit_at(list, watch)? {
                let order = Order::look(&["cat-file", "blob"]).word(content.word());
                names.extend(self.submodules_in(self.ask(order, watch)?, watch)?);
            }
        }
        self.run(order.not_into(&names), watch)
    }

    /// Returns the names in a list of submodules. One that has the marks of a conflict names those of both
    /// sides.
    fn submodules_in(&self, list: Vec<u8>, watch: &Watch<'_>) -> Result<Vec<OsString>, GitError> {
        let read = |list: Vec<u8>| {
            let words = ["config", "-z", "--file", "-", "--name-only", "--get-regexp"];
            let order = Order::look(&words).fixed(r"^submodule\..*\.path$");
            self.run(order.input(list), watch)
        };
        let is_read = |done: &Done| done.ended.went_well() || done.words.is_empty();
        let both = both_sides(&String::from_utf8_lossy(&list));
        let mut done = read(list)?;
        if let Some(both) = both.filter(|_| !is_read(&done)) {
            done = read(both.into_bytes())?;
        }
        if !is_read(&done) {
            return Err(GitError::with_words(Problem::OddModules, done.words));
        }
        let names = done.output.split(|byte| *byte == 0);
        let names =
            names.filter_map(|name| name.strip_prefix(b"submodule.")?.strip_suffix(b".path"));
        // The name can be in any letters, as that of a file.
        let names = names.map(|name| RepoPath::from_git(name).foreign().raw().clone().into());
        Ok(names.collect())
    }

    /// Runs a command and returns what it said, or its problem.
    pub(crate) fn ask(&self, order: Order, watch: &Watch<'_>) -> Result<Vec<u8>, GitError> {
        self.run(order, watch)?.well()
    }

    /// Asks for one line of text.
    pub(crate) fn line(&self, order: Order, watch: &Watch<'_>) -> Result<String, GitError> {
        let text = String::from_utf8_lossy(&self.ask(order, watch)?).into_owned();
        Ok(text.trim_end_matches(['\n', '\r']).to_owned())
    }

    /// Returns the commit that a name stands for, or nothing when there is none.
    pub(crate) fn commit_at(
        &self,
        name: Word,
        watch: &Watch<'_>,
    ) -> Result<Option<CommitId>, GitError> {
        let order = Order::look(&["rev-parse", "--verify", "--quiet", "--end-of-options"]);
        let done = self.run(order.word(name), watch)?;
        if done.ended.went_well() {
            let text = String::from_utf8_lossy(&done.output);
            CommitId::read(text.trim())
                .map(Some)
                .ok_or_else(|| Problem::StrangeAnswer.into())
        } else if done.words.is_empty() {
            Ok(None)
        } else {
            Err(GitError::after(done))
        }
    }

    /// Returns the last commit of what is open now.
    pub(crate) fn last(&self, watch: &Watch<'_>) -> Result<Option<CommitId>, GitError> {
        self.commit_at(Word::fixed("HEAD^{commit}"), watch)
    }
}
