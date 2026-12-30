// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use super::file::{Entry, kept_answers};
use super::git::{GitPlace, GitRefuses, lies_between, refuses_new};
use super::identity;
use super::question::{OwnFolders, TrustQuestion, current_fingerprint, current_fingerprint_of_git};
use crate::path::ProjectRoot;

/// The proof that the user trusts a project.
///
/// Only [`TrustFile`](super::TrustFile) makes one. Ask for it in every function that runs
/// something of a project or in its folder. Git needs a [`TrustedGit`].
///
/// ```compile_fail,E0451
/// use wrensmith_project::{ProjectRoot, trust::TrustedProject};
/// fn sneak_in(root: ProjectRoot) -> TrustedProject {
///     TrustedProject { root }
/// }
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrustedProject {
    root: ProjectRoot,
    own: OwnFolders,
    answers: Answers,
    folder: Option<String>,
}

/// Where the answers are that a proof rests on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Answers {
    /// In this file. The user can take them back there, in any window.
    In(PathBuf),
    /// Nowhere, because they could not be kept. These hold until the app ends.
    OnlyNow(Vec<String>),
}

impl Answers {
    /// Returns what the user agreed to, or nothing when that was taken back.
    fn agreed(
        &self,
        project: &TrustedProject,
        list: impl FnOnce(Entry) -> Vec<String>,
    ) -> Result<Vec<String>, TrustEnded> {
        match self {
            Self::In(file) => kept_answers(file, &project.root)
                .map_err(|_reason| TrustEnded::NoAnswers)?
                .filter(|entry| entry.folder == project.folder)
                .map(list)
                .ok_or(TrustEnded::TakenBack),
            Self::OnlyNow(agreed) => Ok(agreed.clone()),
        }
    }
}

/// The proof that the user agreed to what Git starts in a project.
///
/// Settings and hooks of Git can change without a change in the project itself, so a
/// [`TrustedProject`] says nothing about them. Only [`TrustFile`](super::TrustFile) makes this proof.
///
/// ```compile_fail,E0451
/// use wrensmith_project::trust::{TrustedGit, TrustedProject};
/// fn sneak_in(project: TrustedProject) -> TrustedGit {
///     TrustedGit { project }
/// }
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrustedGit {
    project: TrustedProject,
    answers: Answers,
}

/// Why the answer of the user does not hold any more, so that nothing may start.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TrustEnded {
    /// The settings that decide which programs start are not those that the user saw.
    #[error("the settings that name programs are not those that the user agreed to")]
    ProgramsChanged,
    /// The settings and hooks of Git are not those that the user saw. Ask about Git only.
    #[error("the settings and hooks of Git are not those that the user agreed to")]
    GitChanged,
    /// The file with the answers is gone, broken, from a newer version or cannot be read. Asking again
    /// writes a new one when that is possible, and [`TrustFile::look_up`](super::TrustFile::look_up) says
    /// what is wrong with it.
    #[error("the file with the answers about trust cannot be used")]
    NoAnswers,
    /// The user took the trust back.
    #[error("the user took the trust back")]
    TakenBack,
    /// Another repository lies between the folder where Git would run and the project. Git would take
    /// that one, and nobody was asked about it.
    #[error("another Git repository lies in this folder")]
    AnotherRepository,
    /// Git itself does not work in this repository, because it belongs to another user or because the
    /// settings of the user say so. [`TrustQuestion::git_refuses`] has the reason.
    #[error("Git does not work in this repository")]
    GitRefuses,
    /// One of these settings cannot be read, so nobody knows what it starts.
    #[error("a file that names programs cannot be read")]
    Unreadable,
    /// Another folder stands in the place of the one that the user trusted.
    #[error("another folder stands in this place now")]
    AnotherFolder,
}

impl TrustedProject {
    /// Makes the proof, unless a file that names programs cannot be read.
    pub(super) fn after(question: &TrustQuestion, answers: Answers) -> Option<Self> {
        question.unreadable.is_empty().then(|| Self {
            root: question.root.clone(),
            own: question.own.clone(),
            answers,
            folder: question.folder.clone(),
        })
    }

    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        &self.root
    }

    /// Looks again whether the project names only programs that the user saw.
    ///
    /// The files can change while the project is open, for example with a pull. Call this before
    /// something starts that reads them, such as Cargo. It reads a few small files.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn still_holds(&self) -> Result<(), TrustEnded> {
        self.is_the_folder()?;
        let agreed = self.answers.agreed(self, |entry| entry.programs)?;
        match current_fingerprint(&self.root, &self.own) {
            Some(now) if agreed.contains(&now) => Ok(()),
            Some(_) => Err(TrustEnded::ProgramsChanged),
            None => Err(TrustEnded::Unreadable),
        }
    }

    /// Says why Git itself would not work in a new repository of this project, or nothing when it would.
    ///
    /// `git init` works in a folder of somebody else, and every command after it does not.
    #[must_use]
    pub fn refuses_a_repository(&self) -> Option<GitRefuses> {
        refuses_new(self.root.folder(), &self.own)
    }

    /// Says whether a question is about the folder that this proof is about.
    pub(super) fn is_about(&self, question: &TrustQuestion) -> bool {
        self.root.folder() == question.root.folder() && self.folder == question.folder
    }

    fn is_the_folder(&self) -> Result<(), TrustEnded> {
        if identity::of(self.root.folder()) == self.folder {
            Ok(())
        } else {
            Err(TrustEnded::AnotherFolder)
        }
    }
}

impl TrustedGit {
    /// Makes the proof, unless a file that Git reads cannot be read.
    pub(super) fn after(
        question: &TrustQuestion,
        project: &TrustedProject,
        answers: Answers,
    ) -> Option<Self> {
        let may_run = question.git.is_some() && question.git_refuses.is_none();
        may_run.then(|| Self {
            project: project.clone(),
            answers,
        })
    }

    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        self.project.root()
    }

    /// Looks again whether Git would start only what the user saw.
    ///
    /// A change in the settings of Cargo ends nothing here, so Git can still take it back.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn still_holds(&self) -> Result<(), TrustEnded> {
        self.place().map(drop)
    }

    /// Looks again like [`TrustedGit::still_holds`], and says which repository was looked at. Nothing
    /// means that the project lies in none.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn place(&self) -> Result<Option<GitPlace>, TrustEnded> {
        self.place_from(self.root().folder())
    }

    /// `asked` is the folder where Git would run, which counts for `safe.directory = .`.
    fn place_from(&self, asked: &Path) -> Result<Option<GitPlace>, TrustEnded> {
        self.project.is_the_folder()?;
        let agreed = self.answers.agreed(&self.project, |entry| entry.git)?;
        let (now, place) =
            current_fingerprint_of_git(&self.project.root, asked, &self.project.own)?;
        if agreed.contains(&now) {
            Ok(place)
        } else {
            Err(TrustEnded::GitChanged)
        }
    }

    /// Looks again for a program that runs in a folder of the project.
    ///
    /// `wrensmith_process` calls this before each program that gets this proof.
    ///
    /// # Errors
    ///
    /// Returns [`TrustEnded::AnotherRepository`] when Git could take another repository there, and
    /// another [`TrustEnded`] when the user has to be asked again.
    pub fn place_for(&self, folder: &Path) -> Result<Option<GitPlace>, TrustEnded> {
        // A link can have taken the place of the folder since somebody chose it.
        let now = self.root().resolve(folder);
        if !now.is_ok_and(|now| now.absolute() == folder) {
            return Err(TrustEnded::AnotherFolder);
        }
        if lies_between(self.root(), folder) {
            return Err(TrustEnded::AnotherRepository);
        }
        self.place_from(folder)
    }
}
