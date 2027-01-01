// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use wrensmith_process::{Ended, Program, Programs};
use wrensmith_project::readable;
use wrensmith_project::trust::TrustedProject;

use crate::ask::{Answer, Tools, answer};
use crate::computer::{self, Places, State};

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
    /// Git was not found. Most often it is not installed.
    #[error("Git was not found")]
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
    match computer::in_the_way_of_git(Tools::to_the_end(programs, places)) {
        None => {}
        Some(State::Unknown(_)) => return Err(RepositoryError::NoAnswer),
        Some(_) => return Err(RepositoryError::NoGit),
    }
    if project.refuses_a_repository().is_some() {
        return Err(RepositoryError::AnotherOwner);
    }
    match answer(programs.make_repository(project), &|| true) {
        Answer::Said { ended, .. } if ended.went_well() => Ok(Repository::Started),
        Answer::Said { .. } => Err(RepositoryError::Refused),
        Answer::NotFound | Answer::NotSeen => Err(RepositoryError::NoGit),
        Answer::Refused(_)
        | Answer::NotStarted(_)
        | Answer::ChosenDoesNotStart(_)
        | Answer::HeldUp
        | Answer::TookTooLong => Err(RepositoryError::NoAnswer),
    }
}

/// Why nobody knows which files with settings Git reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum FilesUnknown {
    /// Git was not found, so nothing of the app uses it. Ask again, because somebody can install it meanwhile.
    #[error("Git was not found")]
    NoGit,
    /// This Git is older than 2.42 and cannot tell. The usual places of `OwnFolders` count then.
    #[error("this version of Git does not say which settings it reads")]
    TooOld,
    /// Git did not start, did not end or failed. A setting could be missed, so do not go on with the usual
    /// places. Ask again before the app uses Git.
    #[error("Git gave no answer about its settings")]
    NoAnswer,
}

/// Asks Git which files with settings of the user and the computer it reads, in its order.
///
/// Give them to `OwnFolders::with_settings_of_git`. It waits for Git, so call it in a background task, once
/// for each start of the app. <https://git-scm.com/docs/git-var>
///
/// # Errors
///
/// Returns a [`FilesUnknown`] when Git did not say it about both.
pub fn files_of_git(programs: &Programs, places: &Places) -> Result<Vec<PathBuf>, FilesUnknown> {
    match computer::in_the_way_of_git(Tools::to_the_end(programs, places)) {
        None => {}
        Some(State::Unknown(_)) => return Err(FilesUnknown::NoAnswer),
        Some(_) => return Err(FilesUnknown::NoGit),
    }
    let tools = Tools::to_the_end(programs, places);
    let ask = |what| match tools.ask(Program::named("git"), &["var", what]) {
        Answer::Said {
            ended,
            text,
            errors,
        } => match ended {
            Ended::Code(0) => Ok(text),
            // The user turned this file off, and Git ends like this without a word.
            Ended::Code(1) if text.is_empty() && errors.is_empty() => Ok(text),
            // Git shows how to use the command.
            Ended::Code(129) => Err(FilesUnknown::TooOld),
            _ => Err(FilesUnknown::NoAnswer),
        },
        Answer::NotFound | Answer::NotSeen => Err(FilesUnknown::NoGit),
        Answer::Refused(_)
        | Answer::NotStarted(_)
        | Answer::ChosenDoesNotStart(_)
        | Answer::HeldUp
        | Answer::TookTooLong => Err(FilesUnknown::NoAnswer),
    };
    let of_the_computer = ask("GIT_CONFIG_SYSTEM")?;
    let of_the_user = ask("GIT_CONFIG_GLOBAL")?;
    let files = of_the_computer.lines().chain(of_the_user.lines());
    // `/dev/null` stands for no file at all.
    let is_file = |file: &PathBuf| file.is_absolute() && (file.is_file() || !file.exists());
    Ok(files.map(PathBuf::from).filter(is_file).collect())
}
