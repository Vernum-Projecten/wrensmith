// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A copy of a scene that cannot be saved where it belongs.

use std::path::Path;

use wrensmith_link::message::Refusal;
use wrensmith_project::{Access, save};
use wrensmith_scene::Document;
use wrensmith_scene::file::SaveSceneError;

use crate::disk::not_saved;
use crate::project::UnsavedScene;

/// A scene with its unsaved edits at one moment, to write it to another place. For the desk it stays unsaved.
#[derive(Clone, Debug)]
pub struct SceneCopy {
    pub(crate) of: UnsavedScene,
    pub(crate) text: String,
    pub(crate) goes_along: bool,
}

impl SceneCopy {
    /// Returns the edits that are in the copy. When the copy is written, [`Unsaved::ThrowAway`](crate::Unsaved::ThrowAway)
    /// loses nothing of them.
    #[must_use]
    pub const fn of(&self) -> &UnsavedScene {
        &self.of
    }

    /// Whether the edits that the desk kept come back also after the folder of the project moved. Some disks say too
    /// little for that.
    #[must_use]
    pub const fn goes_along(&self) -> bool {
        self.goes_along
    }

    /// Writes the copy, also over a file that is there. It waits for the disk, so never call it on the interface thread.
    ///
    /// # Errors
    ///
    /// Returns [`Refusal::NotSaved`] when it is not written. A file that was there stays then.
    pub fn save(&self, file: &Path) -> Result<(), Refusal> {
        // As with any save, a mistake of ours must not cost the scene.
        Document::read(&self.text)
            .map_err(SaveSceneError::from)
            .and_then(|_| Ok(save(file, self.text.as_bytes(), Access::LikeOtherFiles)?))
            .map_err(|error| not_saved(&error))
    }
}
