// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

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
}

/// The settings that decide which programs start are not those that the user saw.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the project names other programs than the ones that the user agreed to")]
pub struct ProgramsChanged;

impl TrustedProject {
    pub(super) fn after(question: &TrustQuestion) -> Self {
        Self {
            root: question.root.clone(),
            own: question.own.clone(),
            fingerprint: question.fingerprint.clone(),
        }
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
    /// Returns [`ProgramsChanged`] when the user has to be asked again.
    pub fn still_holds(&self) -> Result<(), ProgramsChanged> {
        if current_fingerprint(&self.root, &self.own) == self.fingerprint {
            Ok(())
        } else {
            Err(ProgramsChanged)
        }
    }
}
