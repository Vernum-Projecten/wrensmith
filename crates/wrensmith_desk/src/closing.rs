// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The way of unsaved edits to the disk while the desk closes.

use std::sync::{Arc, Mutex, PoisonError};

use async_channel::{Receiver, Sender, bounded};
use wrensmith_link::message::{PathInProject, Reason};

use crate::ask::DeskError;
use crate::copy::SceneCopy;

/// Scenes with edits that are not on the disk yet.
type Left = Arc<Mutex<Vec<PathInProject>>>;

/// A scene whose unsaved edits are not written down, so the next start does not have them.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct NotWritten {
    /// The file of the scene.
    pub scene: PathInProject,
    /// Why, in a form that the app can say in another language.
    pub reason: Reason,
}

/// A desk that closes. The writing goes on when this is dropped, until the program ends.
#[must_use = "it says which edits are not written down"]
#[derive(Debug)]
pub struct Closing {
    left: Left,
    pub(crate) copies: Receiver<Vec<SceneCopy>>,
    done: Receiver<Vec<NotWritten>>,
}

impl Closing {
    /// Returns the scenes with edits that are still to be written. The first look can come before the desk
    /// knows them.
    #[must_use]
    pub fn left(&self) -> Vec<PathInProject> {
        let left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        left.clone()
    }

    /// Waits for the scenes that still have unsaved edits at the end, to save them somewhere else. It does not wait until
    /// they are written down. They come once, and the next call has none.
    pub async fn copies(&self) -> Vec<SceneCopy> {
        self.copies.recv().await.unwrap_or_default()
    }

    /// Waits in a task until everything is written. Returns what could not be written.
    ///
    /// # Errors
    ///
    /// Returns [`DeskError::Closed`] when the desk was closed before, or ended by a mistake.
    pub async fn written(&self) -> Result<Vec<NotWritten>, DeskError> {
        self.done.recv().await.map_err(|_gone| DeskError::Closed)
    }

    /// Waits until everything is written. Returns what could not be written. Never call it on the interface
    /// thread.
    ///
    /// # Errors
    ///
    /// Returns [`DeskError::Closed`] when the desk was closed before, or ended by a mistake.
    pub fn wait(&self) -> Result<Vec<NotWritten>, DeskError> {
        self.done.recv_blocking().map_err(|_gone| DeskError::Closed)
    }
}

/// The side of the desk.
#[derive(Debug)]
pub(crate) struct Writes {
    left: Left,
    copies: Sender<Vec<SceneCopy>>,
    done: Sender<Vec<NotWritten>>,
}

impl Writes {
    pub(crate) fn new() -> (Self, Closing) {
        let (tell, done) = bounded(1);
        let (give, copies) = bounded(1);
        let left = Left::default();
        let writes = Self {
            left: Arc::clone(&left),
            copies: give,
            done: tell,
        };
        let closing = Closing { left, copies, done };
        (writes, closing)
    }

    pub(crate) fn are_left(&self, scenes: Vec<PathInProject>) {
        *self.left.lock().unwrap_or_else(PoisonError::into_inner) = scenes;
    }

    pub(crate) fn can_be_copied(&self, scenes: Vec<SceneCopy>) {
        let _is_heard = self.copies.try_send(scenes);
    }

    pub(crate) fn are_done(self, not_written: Vec<NotWritten>) {
        self.are_left(Vec::new());
        // The app may have ended its waiting.
        let _is_heard = self.done.try_send(not_written);
    }
}
