// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use wrensmith_process::{Program, Programs};
use wrensmith_project::readable;
use wrensmith_project::trust::TrustedProject;

use crate::ask::{Answer, answer};
use crate::computer::ask_there;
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
    /// The folder belongs to another user, or its disk keeps no owners, so Git would work in no
    /// repository there. `TrustedProject::refuses_a_repository` has the reason and what helps.
    #[error("Git would not work in this folder, because it belongs to another user")]
    AnotherOwner,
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
    if project.refuses_a_repository().is_some() {
        return Err(RepositoryError::AnotherOwner);
    }
    match answer(programs.make_repository(project)) {
        Answer::Said { ended, .. } if ended.went_well() => Ok(Repository::Started),
        Answer::Said { .. } => Err(RepositoryError::Refused),
        Answer::NotFound => Err(RepositoryError::NoGit),
        Answer::NotStarted | Answer::TookTooLong => Err(RepositoryError::NoAnswer),
    }
}

/// Asks Git which files with settings of the user and the computer it reads, in its order.
///
/// Give them to `OwnFolders::with_settings_of_git`. Nothing comes back when there is no Git, or one that
/// is older than 2.42 and cannot tell; then the usual places count. It waits for Git, so call it in a
/// background task, once for each start of the app.
///
/// <https://git-scm.com/docs/git-var>
#[must_use]
pub fn files_of_git(programs: &Programs, places: &Places) -> Option<Vec<PathBuf>> {
    if !computer::may_start_git(programs, places) {
        return None;
    }
    let ask = |what| match ask_there(programs, places, Program::named("git"), &["var", what]) {
        Answer::Said { ended, text, .. } if ended.went_well() => Some(text),
        _ => None,
    };
    let of_the_user = ask("GIT_CONFIG_GLOBAL")?;
    // Git ends with an error when the user turned this file off.
    let of_the_computer = ask("GIT_CONFIG_SYSTEM").unwrap_or_default();
    let files = of_the_computer.lines().chain(of_the_user.lines());
    // `/dev/null` stands for no file at all.
    let is_file = |file: &PathBuf| file.is_absolute() && (file.is_file() || !file.exists());
    Some(files.map(PathBuf::from).filter(is_file).collect())
}
