// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::PoisonError;

use wrensmith_desk::SceneCopy;
use wrensmith_link::message::PathInProject;

use super::writes::Writes;

/// The unsaved work of scenes that closed because their folder is not the trusted one any more.
#[derive(Clone)]
pub(crate) struct LeftWork(pub(super) Writes);

impl LeftWork {
    /// Waits for the scenes with unsaved edits. Nothing reads the folder for it. The next call has none.
    pub(crate) async fn copies(&self) -> Vec<SceneCopy> {
        self.0.closing.copies().await
    }

    /// Waits until the work is written down for the next time, and returns the scenes for which that failed. Nothing
    /// when nobody knows it.
    pub(crate) async fn not_kept(&self) -> Option<Vec<PathInProject>> {
        self.0.done().await;
        self.0.missing.get().cloned()
    }

    /// Notes that the person has the work of a scene somewhere else, or gave it up. Then the next start does not call
    /// it lost.
    pub(crate) fn is_settled(&self, scene: PathInProject) {
        let mut settled = self
            .0
            .settled
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        settled.insert(scene);
    }

    /// The same on a disk that takes long. It is done when the sender goes.
    #[cfg(test)]
    pub(crate) fn that_waits(mut self) -> (Self, async_channel::Sender<()>) {
        // The answer is read once, right behind the sign. So the real disk has to be done before that.
        futures_lite::future::block_on(self.0.done());
        let (until_then, ends) = async_channel::bounded(1);
        self.0.ends = ends;
        (self, until_then)
    }
}
