// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Works with the tools that the user has for Rust: looks whether they are there, starts a Git
//! repository for a new project, and builds a project.
//!
//! Programs start through `wrensmith_process`, and in a project only with the proof that the user
//! trusts it.
//!
//! - [`computer`]: which tools and libraries are there, and how to get what is missing
//! - [`Build`]: one build of a game, with its progress and its messages
//! - [`RunningGame`]: a game in its own window
//! - [`disks_of_macos`]: where disks appear on macOS
//! - [`start_repository`]: the Git repository of a new project
//! - [`files_of_git`]: where Git keeps the settings of the user

mod ask;
mod build;
pub mod computer;
mod disks;
mod game;
mod repository;
mod words;

pub use build::{
    Build, BuildEvent, BuildMessage, Failure, NotStarted, Outcome, Phase, Place, Progress, Weight,
};
pub use disks::disks_of_macos;
pub use game::{GameEnd, RunningGame};
pub use repository::{FilesUnknown, Repository, RepositoryError, files_of_git, start_repository};
