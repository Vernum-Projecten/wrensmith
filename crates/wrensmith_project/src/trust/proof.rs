// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::identity;
use super::question::{OwnFolders, TrustQuestion, current_fingerprint};
use crate::path::ProjectRoot;

/// The proof that the user trusts a project.
///
/// Only [`TrustFile`](super::TrustFile) makes one. Ask for it in every function that runs
/// something of a project or in its folder.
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
    fingerprint: String,
    folder: Option<String>,
}

/// Why the answer of the user does not hold any more, so that nothing may start.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TrustEnded {
    /// The settings that decide which programs start are not those that the user saw.
    #[error("the settings that name programs are not those that the user agreed to")]
    ProgramsChanged,
    /// One of these settings cannot be read, so nobody knows what it starts.
    #[error("a file that names programs cannot be read")]
    Unreadable,
    /// Another folder stands in the place of the one that the user trusted.
    #[error("another folder stands in this place now")]
    AnotherFolder,
}

impl TrustedProject {
    /// Makes the proof, unless a file that names programs cannot be read.
    pub(super) fn after(question: &TrustQuestion) -> Option<Self> {
        question.unreadable.is_empty().then(|| Self {
            root: question.root.clone(),
            own: question.own.clone(),
            fingerprint: question.fingerprint.clone(),
            folder: question.folder.clone(),
        })
    }

    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        &self.root
    }

    /// Looks again whether the project still names the programs that the user saw.
    ///
    /// The files can change while the project is open, for example with a pull. Call this before
    /// something starts that reads them, such as Cargo. It reads a few small files.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn still_holds(&self) -> Result<(), TrustEnded> {
        if identity::of(self.root.folder()) != self.folder {
            return Err(TrustEnded::AnotherFolder);
        }
        match current_fingerprint(&self.root, &self.own) {
            Some(now) if now == self.fingerprint => Ok(()),
            Some(_) => Err(TrustEnded::ProgramsChanged),
            None => Err(TrustEnded::Unreadable),
        }
    }
}
