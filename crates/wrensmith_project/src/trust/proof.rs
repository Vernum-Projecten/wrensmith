// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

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
    /// What the user agreed to: now, and earlier in this folder.
    agreed: Vec<String>,
    folder: Option<String>,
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
    agreed: Vec<String>,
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
    /// One of these settings cannot be read, so nobody knows what it starts.
    #[error("a file that names programs cannot be read")]
    Unreadable,
    /// Another folder stands in the place of the one that the user trusted.
    #[error("another folder stands in this place now")]
    AnotherFolder,
}

impl TrustedProject {
    /// Makes the proof, unless a file that names programs cannot be read.
    pub(super) fn after(question: &TrustQuestion, agreed: &[String]) -> Option<Self> {
        question.unreadable.is_empty().then(|| Self {
            root: question.root.clone(),
            own: question.own.clone(),
            agreed: agreed.to_owned(),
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
        match current_fingerprint(&self.root, &self.own) {
            Some(now) if self.agreed.contains(&now) => Ok(()),
            Some(_) => Err(TrustEnded::ProgramsChanged),
            None => Err(TrustEnded::Unreadable),
        }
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
        agreed: &[String],
    ) -> Option<Self> {
        question.git.is_some().then(|| Self {
            project: project.clone(),
            agreed: agreed.to_owned(),
        })
    }

    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        self.project.root()
    }

    /// Looks again whether Git would start only what the user saw.
    ///
    /// `wrensmith_process` calls this just before each program that gets this proof. A change in the
    /// settings of Cargo ends nothing here, so Git can still take it back.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn still_holds(&self) -> Result<(), TrustEnded> {
        self.project.is_the_folder()?;
        match current_fingerprint_of_git(&self.project.root, &self.project.own) {
            Some(now) if self.agreed.contains(&now) => Ok(()),
            Some(_) => Err(TrustEnded::GitChanged),
            None => Err(TrustEnded::Unreadable),
        }
    }
}
