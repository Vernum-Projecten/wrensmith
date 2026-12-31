// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What can go wrong, what a person can do then, and the words of Git.
//!
//! - `kinds`: every problem as a type
//! - `reader`: finds the problem in what Git said

mod kinds;
mod reader;

use std::io;

use wrensmith_process::{FindError, NotForGit, RequestError, StartError};
use wrensmith_project::SaveError;
use wrensmith_project::trust::TrustEnded;

pub use kinds::{NextStep, Problem};

use crate::run::{Done, Words};

/// Why something with Git did not work.
///
/// Show a text for [`GitError::problem`], what helps from [`Problem::next_step`], and below them
/// [`GitError::words`] in full, in a form that can be copied. The [`Display`](std::fmt::Display) form has
/// no words of Git and no names from the project, so it can go into a log.
#[derive(Debug, thiserror::Error)]
#[error("{problem}")]
pub struct GitError {
    #[source]
    problem: Box<Problem>,
    words: Words,
}

impl GitError {
    pub(crate) fn with_words(problem: Problem, words: Words) -> Self {
        Self {
            problem: Box::new(problem),
            words,
        }
    }

    /// Says whether a command said something that tells what the problem was.
    pub(crate) fn is_known(done: &Done) -> bool {
        !matches!(reader::read(done), Problem::Other)
    }

    /// Finds the problem in what a command said.
    pub(crate) fn after(done: Done) -> Self {
        Self::with_words(reader::read(&done), done.words)
    }

    /// Returns what went wrong.
    #[must_use]
    pub fn problem(&self) -> &Problem {
        &self.problem
    }

    /// Takes out what went wrong.
    #[must_use]
    pub fn into_problem(self) -> Problem {
        *self.problem
    }

    /// Returns everything that Git, a hook and the server said. It is empty when the app itself saw the
    /// problem before Git did.
    #[must_use]
    pub const fn words(&self) -> &Words {
        &self.words
    }
}

impl From<Problem> for GitError {
    fn from(problem: Problem) -> Self {
        Self::with_words(problem, Words::default())
    }
}

impl From<io::Error> for GitError {
    fn from(error: io::Error) -> Self {
        if is_no_room(&error) {
            Problem::DiskFull.into()
        } else {
            Problem::Files(error).into()
        }
    }
}

impl From<SaveError> for GitError {
    fn from(error: SaveError) -> Self {
        let cause = std::error::Error::source(&error);
        let cause = cause.and_then(|cause| cause.downcast_ref::<io::Error>());
        if cause.is_some_and(is_no_room) {
            Problem::DiskFull.into()
        } else {
            Problem::NotSaved(error).into()
        }
    }
}

fn is_no_room(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

impl From<RequestError> for GitError {
    fn from(error: RequestError) -> Self {
        match error {
            RequestError::LooksLikeAnOption => Problem::OddName.into(),
            other => Problem::Files(io::Error::new(io::ErrorKind::InvalidFilename, other)).into(),
        }
    }
}

impl From<StartError> for GitError {
    fn from(error: StartError) -> Self {
        match error {
            StartError::Find(FindError::ChosenIsNoProgram(place)) => {
                Problem::ChosenGitIsNotThere(place)
            }
            StartError::Find(_) => Problem::NoGit,
            StartError::Git(NotForGit::Ended(ended)) => Problem::AskAboutTrust(ended),
            StartError::Git(_) => Problem::AskAboutTrust(TrustEnded::GitChanged),
            StartError::Stopped => Problem::Stopped,
            other => Problem::DidNotStart(other),
        }
        .into()
    }
}
