// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use wrensmith_build::computer::{Checked, Help, Part, Places, State, WhyUnknown, check};
use wrensmith_process::Programs;
use wrensmith_project::trust::TrustedGit;
use wrensmith_project::{Folders, create_private_folder};

use crate::ask::Ready;
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Runner, Watch};

/// The start of the names of our folders for single commands.
pub(crate) const OWN: &str = "command-";

/// Such a folder is this old only when the app was killed.
const LEFT_BEHIND: Duration = Duration::from_hours(48);

/// The Git of this computer. The app has one of these, and a clone of it is the same one.
#[derive(Clone, Debug)]
pub struct GitProgram {
    runner: Arc<Runner>,
}

/// What [`GitProgram::open`] needs.
#[derive(Debug)]
pub struct Setup {
    /// What starts programs.
    pub programs: Arc<Programs>,
    /// Where to look for the tools of the computer.
    pub places: Places,
    /// The folders of the app.
    pub folders: Folders,
    /// The program file of the app, from [`std::env::current_exe`]. Git starts it to ask something.
    pub app: PathBuf,
    /// Shows that `main` answers for Git then, from [`answer_for_git`](crate::ask::answer_for_git).
    pub ready: Ready,
}

/// Why the app cannot work with Git on this computer.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NoGit {
    /// Git was not found or is too old, or does not work. This says which, and how to get it on this system.
    #[error("Git cannot be used on this computer")]
    Computer(Box<Checked>),
    /// Git is there and gave no answer, for example while the computer stands still. Offer to try it again,
    /// and never to install it.
    #[error("Git is there and gave no answer")]
    NoAnswer,
    /// Git is there and could not be started, for this reason. An example is a file without the right to run.
    #[error("Git could not be started: {0}")]
    NotStarted(String),
    /// The app could not make a folder for itself.
    #[error("the app has no folder for its work with Git")]
    Files(#[from] io::Error),
}

impl NoGit {
    /// Returns the official pages that say how to get Git.
    #[must_use]
    pub fn help(&self) -> &[Help] {
        match self {
            Self::Computer(checked) => &checked.help,
            Self::NoAnswer | Self::NotStarted(_) | Self::Files(_) => &[],
        }
    }
}

/// Whether Git LFS can bring large files.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lfs {
    /// It is installed and set up.
    Ready,
    /// It is installed, and `git lfs install` was not run yet.
    NotSetUp,
    /// It is not installed. <https://git-lfs.com> says how.
    Missing,
}

impl GitProgram {
    /// Looks for Git and gets ready to use it. It starts Git once.
    ///
    /// This can wait for the environment of the person and for a slow start. So call it in the background,
    /// and show that the app waits. It changes nothing, so whoever does not want to wait can leave it.
    ///
    /// # Errors
    ///
    /// Returns [`NoGit`] with what helps on this system.
    pub fn open(setup: Setup) -> Result<Self, NoGit> {
        let Setup {
            programs,
            places,
            folders,
            app,
            ready: _,
        } = setup;
        // Somebody who does not want to wait leaves it, so nothing stops it from here.
        let checked = check(&programs, &places, Part::Git, &|| true).ok_or(NoGit::NoAnswer)?;
        let version = match checked.state {
            State::Found(version) => version.as_deref().and_then(first_two),
            State::Unknown(
                WhyUnknown::HeldUp | WhyUnknown::TookTooLong | WhyUnknown::CannotTell { .. },
            ) => {
                return Err(NoGit::NoAnswer);
            }
            State::Unknown(WhyUnknown::DidNotStart(why) | WhyUnknown::NotStarted(Some(why))) => {
                return Err(NoGit::NotStarted(why));
            }
            _ => return Err(NoGit::Computer(Box::new(checked))),
        };
        let private = folders.cache().join("git");
        create_private_folder(&private)?;
        remove_left_behind(&private);
        Ok(Self {
            runner: Arc::new(Runner::new(programs, folders, app, private, version)),
        })
    }

    /// Opens the repository of a project. It reads files and starts Git only when the settings of the
    /// repository name another folder for its files.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NoRepository`](crate::Problem::NoRepository) when the project lies in none, and
    /// [`Problem::AskAboutTrust`](crate::Problem::AskAboutTrust) when the proof does not hold any more.
    pub fn repository(&self, git: &TrustedGit) -> Result<Repository, GitError> {
        Repository::open(Arc::clone(&self.runner), git)
    }

    /// Says whether Git LFS is there.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when Git gave no answer.
    pub fn large_files(&self, watch: &Watch<'_>) -> Result<Lfs, GitError> {
        let version = Order::look(&["lfs", "version"]);
        if !self.runner.run_nowhere(version, watch)?.ended.went_well() {
            return Ok(Lfs::Missing);
        }
        let filter = Order::look(&["config", "--get", "filter.lfs.process"]);
        let is_set_up = self.runner.run_nowhere(filter, watch)?.ended.went_well();
        Ok(if is_set_up { Lfs::Ready } else { Lfs::NotSetUp })
    }

    /// Gets ready for the end of the app. Call it in a background task when the person quits, and show that
    /// something is being finished when it takes more than a moment.
    ///
    /// Commands that only read or that talk to a server stop, and nothing new starts after the rest. A
    /// switch, a merge or throwing files away goes to its end, because half of it would leave files of two
    /// versions. It returns `false` when that takes longer than `limit`. The person can wait on, or end the
    /// app all the same.
    #[must_use]
    pub fn end(&self, limit: Duration) -> bool {
        self.runner.end(limit)
    }

    pub(crate) fn runner(&self) -> &Runner {
        &self.runner
    }
}

/// Reads the first two numbers of a version, such as 2 and 54.
fn first_two(version: &str) -> Option<(u32, u32)> {
    let mut numbers = version.split('.').map(str::parse);
    Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
}

/// Removes the folders of commands during which the app was killed.
fn remove_left_behind(private: &Path) {
    // NOTE: our own design; what stays takes a little space and does no harm.
    let Ok(entries) = private.read_dir() else {
        return;
    };
    for entry in entries.flatten() {
        let is_ours = entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(OWN.as_bytes());
        let changed = entry.metadata().and_then(|entry| entry.modified());
        let is_old = changed.is_ok_and(|changed| {
            SystemTime::now()
                .duration_since(changed)
                .is_ok_and(|age| age > LEFT_BEHIND)
        });
        if is_ours && is_old {
            drop(fs::remove_dir_all(entry.path()));
        }
    }
}
