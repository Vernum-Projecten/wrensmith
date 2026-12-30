// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use wrensmith_process::{Folder, Program, Programs};
use wrensmith_project::readable;
use wrensmith_project::trust::TrustedProject;

use crate::ask::{Answer, ask};
use crate::computer::{self, Places};

/// What came of starting a repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Repository {
    /// The project has a new repository without a commit.
    Started,
    /// The project lies in this folder, which is a repository already. Nothing changed.
    AlreadyIn(PathBuf),
}

/// Why a project got no repository. The project itself is whole and works.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum RepositoryError {
    /// Git is not installed.
    #[error("Git is not installed")]
    NoGit,
    /// Git did not start, or did not end.
    #[error("Git gave no answer")]
    NoAnswer,
    /// Git ended with a mistake.
    #[error("Git could not start a repository")]
    Refused,
}

/// Starts a Git repository for a new project, unless it lies in one.
///
/// It waits for Git, so call it in a background task.
///
/// # Errors
///
/// Returns a [`RepositoryError`] when the project has no repository afterwards.
pub fn start_repository(
    programs: &Programs,
    project: &TrustedProject,
    places: &Places,
) -> Result<Repository, RepositoryError> {
    let root = project.root().folder();
    let is_repository = |folder: &&std::path::Path| folder.join(".git").symlink_metadata().is_ok();
    if let Some(folder) = root.ancestors().find(is_repository) {
        return Ok(Repository::AlreadyIn(readable(folder).into_owned()));
    }
    if !computer::may_start_git(programs, places) {
        return Err(RepositoryError::NoGit);
    }
    let git = Program::named("git");
    match ask(
        programs,
        git,
        Folder::project(project),
        &["init", "--quiet"],
    ) {
        Answer::Said { ended, .. } if ended.went_well() => Ok(Repository::Started),
        Answer::Said { .. } => Err(RepositoryError::Refused),
        Answer::NotFound => Err(RepositoryError::NoGit),
        Answer::NotStarted | Answer::TookTooLong => Err(RepositoryError::NoAnswer),
    }
}
