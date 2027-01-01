// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Works with Git in a project, through the Git that is installed on the computer.
//!
//! That Git has the sign-in, the SSH keys, the hooks, the signing and Git LFS of the person. The app starts
//! it, reads the output that it makes for programs, and stores no password, key or token.
//!
//! - [`GitProgram`] finds Git, and copies a project from an [`Address`]
//! - [`Repository`] does everything in a project: the state, the changes of a file, commits, branches,
//!   fetch, pull and push. It takes a [`TrustedGit`](wrensmith_project::trust::TrustedGit), so nothing
//!   runs in a project that nobody trusts
//! - [`Watch`] hears the progress and the questions of a command, and stops it
//! - [`GitError`] has the [`Problem`], what helps, and the full words of Git
//! - [`ask`] answers the questions of Git and SSH, such as one for a password
//!
//! Every function here waits for Git, so call it in a background task.
//!
//! What a repository says comes as [`Foreign`](wrensmith_project::Foreign) or a type around it. No name can
//! become an option or a second command. Other repositories inside the project are left alone, because their
//! settings can name programs.
//!
//! ```no_run
//! use wrensmith_git::{Choice, GitProgram, NewCommit, News, Watch};
//! use wrensmith_project::trust::TrustedGit;
//!
//! # fn show<T: std::fmt::Debug>(_: T) {}
//! # fn is_wanted() -> bool { true }
//! fn commit_everything(
//!     program: &GitProgram,
//!     git: &TrustedGit,
//! ) -> Result<(), Box<dyn std::error::Error>> {
//!     let tell = |news| match news {
//!         News::Progress(progress) => show(progress),
//!         // A screen keeps the question until the person answers. Dropping it says no.
//!         News::Question(question) => drop(question),
//!         other => show(other),
//!     };
//!     let watch = Watch::new(&tell, &is_wanted);
//!     let repository = program.repository(git)?;
//!     let state = repository.state(&watch)?;
//!     let new = NewCommit {
//!         message: "Creatures that are fast use more energy".into(),
//!         what: state.files.into_iter().map(|file| Choice::Whole(file.path)).collect(),
//!         replaces: None,
//!         index_can_go: false,
//!         marks_can_stay: false,
//!     };
//!     show(repository.commit(&new, &watch)?);
//!     Ok(())
//! }
//! ```

#![cfg_attr(
    test,
    expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )
)]

pub mod ask;
mod branches;
mod changes;
mod commit;
mod index;
mod locks;
mod names;
mod on_disk;
mod problem;
mod program;
mod remotes;
mod repository;
mod run;
mod state;
mod throwing;
mod tidy;

pub use branches::{Branch, Branches, CleanedUp, Place, WithoutBranch};
pub use changes::{
    Choice, ChosenLines, Content, FileChanges, HowMuch, Line, LineEnd, LineOf, Part, Pointer,
    Sizes, Version,
};
pub use commit::{Committed, LastCommit, NewCommit, Person};
pub use locks::{HeldBy, Lock};
pub use names::{
    Address, AddressKind, AddressProblem, BranchName, CommitId, NameProblem, RemoteName, RepoPath,
};
pub use problem::{GitError, NextStep, Problem};
pub use program::{GitProgram, Lfs, NoGit, Setup};
pub use remotes::{AtAddress, Force, Gone, Join, NewCopy, Pulled, PushTarget, Pushed, Remote};
pub use repository::Repository;
pub use run::{News, Progress, Step, Watch, Words};
pub use state::{
    Apart, Change, ChangedFile, Conflict, FileKind, GoingOn, Head, InIndex, LostSteps, OpenStep,
    State, StepDoes, Upstream,
};
pub use throwing::{
    InCheckpoint, Leaving, LeftBehind, LeftOut, LeftState, NamedCommit, StepIs, ToLeave, ToSkip,
    ToThrowAway, WentOn, WhyLeftOut,
};
