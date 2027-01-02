// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::PoisonError;

use wrensmith_desk::SceneCopy;
use wrensmith_link::message::PathInProject;

use super::writes::Writes;

/// The unsaved work of scenes that closed because their folder is not the trusted one any more.
#[derive(Clone)]
pub(crate) struct LeftWork {
    writes: Writes,
    /// Holds the scenes back in a test until the sender goes.
    #[cfg(test)]
    late: Option<async_channel::Receiver<()>>,
}

impl LeftWork {
    pub(super) const fn new(writes: Writes) -> Self {
        Self {
            writes,
            #[cfg(test)]
            late: None,
        }
    }

    /// Waits for the scenes with unsaved edits. Nothing reads the folder for it. The next call has none.
    pub(crate) async fn copies(&self) -> Vec<SceneCopy> {
        #[cfg(test)]
        if let Some(late) = &self.late {
            assert!(late.recv().await.is_err(), "nobody sends anything");
        }
        self.writes.closing.copies().await
    }

    /// Waits until the work is written down for the next time, and returns the scenes for which that failed. Nothing
    /// when nobody knows it.
    pub(crate) async fn not_kept(&self) -> Option<Vec<PathInProject>> {
        self.writes.done().await;
        self.writes.missing.get().cloned()
    }

    /// Notes that the person has the work of a scene somewhere else, or gave it up. Then the next start does not call
    /// it lost.
    pub(crate) fn is_settled(&self, scene: PathInProject) {
        let mut settled = self
            .writes
            .settled
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        settled.insert(scene);
    }

    /// The same on a disk that takes long. It is done when the sender goes.
    #[cfg(test)]
    pub(crate) fn that_waits(mut self) -> (Self, async_channel::Sender<()>) {
        // The answer is read once, right behind the sign. So the real disk has to be done before that.
        futures_lite::future::block_on(self.writes.done());
        let (until_then, ends) = async_channel::bounded(1);
        self.writes.ends = ends;
        (self, until_then)
    }

    /// The same when not even the scenes are there before the sender goes.
    #[cfg(test)]
    pub(crate) fn that_is_late(mut self) -> (Self, async_channel::Sender<()>) {
        let (until_then, late) = async_channel::bounded(1);
        self.late = Some(late);
        (self, until_then)
    }
}
