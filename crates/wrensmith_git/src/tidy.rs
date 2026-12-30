// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

impl Repository {
    /// Lets Git put its own files in order, when it thinks that it is time.
    ///
    /// A terminal does this in the background after a fetch or a commit. The app would end that halfway when
    /// it closes, so call this in a background task after such a command. Most times it does nothing.
    ///
    /// <https://git-scm.com/docs/git-maintenance>
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when it did not work. Nothing depends on it.
    pub fn tidy(&self, watch: &Watch<'_>) -> Result<(), GitError> {
        let order = Order::work(&["maintenance", "run", "--auto", "--quiet"]);
        self.ask(order, watch).map(drop)
    }
}
