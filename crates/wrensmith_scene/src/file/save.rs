// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes the file of a scene. Only the app does that.

use std::sync::Arc;

use wrensmith_bsn::Mistake;
use wrensmith_place::ProjectPath;
use wrensmith_project::{Access, SaveError, Saving, save_in_project};

use super::{Fingerprint, Known, ReadError, Saved, fingerprint};
use crate::document::Document;
use crate::history::OpenScene;
use crate::join::Start;

/// A reason why a scene was not saved. The old file is still whole.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SaveSceneError {
    /// Another program changed the file after it was read, or removed or made it.
    #[error("another program changed the file")]
    ChangedOutside,
    /// The file that is there cannot be read, so nobody knows what a save would replace.
    #[error("the old file cannot be read")]
    Unknown(#[from] ReadError),
    /// The new text is no scene, which is a mistake of ours. Nobody could open it again.
    #[error("the scene could not be read again after saving, because of {0}")]
    NotReadable(#[from] Mistake),
    /// The file could not be written.
    #[error("the scene cannot be saved")]
    Save(#[from] SaveError),
}

/// The text of a scene at one moment, to save it while the person works on.
#[derive(Clone, Debug)]
pub struct ToSave {
    pub(super) text: String,
    /// What the file has, as far as the scene knows.
    pub(super) replaces: Known,
    /// What the scene hears when it worked.
    pub(crate) saved: Saved,
}

impl ToSave {
    /// Returns the text that will be in the file.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Saves the scene, unless another program changed its file.
    ///
    /// The new text is read first, as when the scene is opened. So a mistake of ours costs a save and
    /// never the scene.
    ///
    /// # Errors
    ///
    /// Returns an error when the file changed, cannot be read or cannot be written, and when the new
    /// text is no scene. The old file stays then.
    pub fn save(&self, place: &ProjectPath) -> Result<Saved, SaveSceneError> {
        let is_known = || Ok::<_, SaveSceneError>(self.replaces.has(fingerprint(place)?));
        // The first look spares the work, and the last one is just before the file goes.
        if !is_known()? {
            return Err(SaveSceneError::ChangedOutside);
        }
        Document::read(&self.text)?;
        let text = self.text.as_bytes();
        match save_in_project(place, text, Access::LikeOtherFiles, is_known)? {
            Saving::Saved => Ok(self.saved.clone()),
            Saving::Stopped => Err(SaveSceneError::ChangedOutside),
        }
    }
}

impl OpenScene {
    /// Takes the text at this moment, to save it on another thread.
    ///
    /// A gesture that goes on becomes another step, because this moment is a place to come back to.
    /// Several can be on their way. Save them in the order in which they were taken.
    pub fn to_save(&mut self) -> ToSave {
        self.end_gesture();
        let replaces = self.known();
        let text = self.document.write();
        let fingerprint = Fingerprint::of(text.as_bytes());
        let number = self.next_save;
        self.next_save = number.saturating_add(1);
        // The same text twice is one content of the file.
        self.saving.retain(|save| save.fingerprint != fingerprint);
        let saved = Saved {
            moment: self.moment(),
            others: self.newest_of_others(),
            number,
            fingerprint,
            start: Arc::new(Start {
                text: text.clone(),
                things: self.document.all_things(),
            }),
        };
        // One that may replace nothing is refused, so the file never has it from us.
        if !replaces.0.is_empty() {
            self.saving.push(saved.clone());
        }
        ToSave {
            text,
            replaces,
            saved,
        }
    }
}
