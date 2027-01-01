// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One file with its new text, for a question that a person answers.

use wrensmith_place::ProjectRoot;

use super::{Proposal, TextChange, WriteError};

impl TextChange {
    /// Returns the lines that are new, as a person reads them before the file changes.
    #[must_use]
    pub fn new_lines(&self) -> Vec<&str> {
        let old: Vec<&str> = self.before.lines().collect();
        let new = self.after.lines().filter(|line| !old.contains(line));
        new.map(str::trim).collect()
    }

    /// Returns the change that takes this one back.
    #[must_use]
    pub fn back(&self) -> Self {
        Self {
            file: self.file.clone(),
            before: self.after.clone(),
            after: self.before.clone(),
        }
    }

    /// Writes the file, when it still says what it said.
    ///
    /// # Errors
    ///
    /// Returns a [`WriteError`] when the file stayed as it was.
    pub fn write(&self, root: &ProjectRoot) -> Result<(), WriteError> {
        let proposal = Proposal {
            changes: vec![self.clone()],
            by_hand: Vec::new(),
        };
        proposal.write(root)
    }
}
