// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading, saving and recovering scenes. All of it waits for the disk.

mod kept;
mod recovery;

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use wrensmith_bsn::Limits;
use wrensmith_project::{Access, ProjectPath, SaveError, Saving, save_if};

use crate::history::{OpenScene, StepId};
pub use recovery::{RecoverError, Recovered, Recovery};

/// What tells one content of a file from another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fingerprint(pub(crate) [u8; 32]);

impl Fingerprint {
    /// Computes it from all bytes of a file.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }
}

/// A reason why the file of a scene cannot be read.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReadError {
    /// The system does not give the file.
    #[error("{} cannot be read", .path.display())]
    System {
        /// The file.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// It is a folder or something else.
    #[error("{} is not a file", .0.display())]
    NotAFile(PathBuf),
    /// The file is larger than a scene may be.
    #[error("{} is larger than a scene may be", .0.display())]
    TooLarge(PathBuf),
    /// The file is not text in UTF-8.
    #[error("{} is not text in UTF-8, from line {line} on", .path.display())]
    NotText {
        /// The file.
        path: PathBuf,
        /// The first line that is wrong, counted from 1.
        line: usize,
    },
}

/// Reads the text of a scene, for [`OpenScene::from_file`].
///
/// # Errors
///
/// Returns an error when the file cannot be read, is too large or is no text.
pub fn read(path: &Path) -> Result<String, ReadError> {
    let bytes = read_bytes(path)?;
    String::from_utf8(bytes).map_err(|error| {
        let right = error.utf8_error().valid_up_to();
        let before = error.as_bytes().get(..right).unwrap_or_default();
        let before = String::from_utf8_lossy(before);
        ReadError::NotText {
            path: path.to_owned(),
            line: before.matches('\n').count().saturating_add(1),
        }
    })
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, ReadError> {
    let system = |source| ReadError::System {
        path: path.to_owned(),
        source,
    };
    // Opening a pipe would wait for ever.
    if !path.metadata().map_err(system)?.is_file() {
        return Err(ReadError::NotAFile(path.to_owned()));
    }
    let most = Limits::default().bytes;
    let file = File::open(path).map_err(system)?;
    let mut bytes = Vec::new();
    let one_more = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    file.take(one_more)
        .read_to_end(&mut bytes)
        .map_err(system)?;
    if bytes.len() > most {
        return Err(ReadError::TooLarge(path.to_owned()));
    }
    Ok(bytes)
}

/// What a look at the file of an open scene found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Look {
    /// It has what it had.
    Same,
    /// Another program changed it. This is the text for [`OpenScene::read_again`].
    Changed(String),
    /// It is gone.
    Gone,
}

/// Looks whether the file of a scene is still what it was.
///
/// `known` comes from [`OpenScene::fingerprint`].
///
/// # Errors
///
/// Returns an error when the file is there and cannot be read.
pub fn look(path: &Path, known: Option<Fingerprint>) -> Result<Look, ReadError> {
    match fingerprint(path)? {
        None => Ok(Look::Gone),
        found if found == known => Ok(Look::Same),
        Some(_) => read(path).map(Look::Changed),
    }
}

/// Returns the fingerprint of a file, or nothing when it is not there.
fn fingerprint(path: &Path) -> Result<Option<Fingerprint>, ReadError> {
    match read_bytes(path) {
        Ok(bytes) => Ok(Some(Fingerprint::of(&bytes))),
        Err(ReadError::System { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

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
    /// The file could not be written.
    #[error("the scene cannot be saved")]
    Save(#[from] SaveError),
}

/// The text of a scene at one moment, to save it while the person works on.
#[derive(Clone, Debug)]
pub struct ToSave {
    text: String,
    /// The last step in it.
    moment: StepId,
    /// What the file has, as far as the scene knows.
    replaces: Option<Fingerprint>,
}

/// A save that worked, for [`OpenScene::was_saved`].
#[derive(Clone, Copy, Debug)]
pub struct Saved {
    moment: StepId,
    fingerprint: Fingerprint,
}

impl ToSave {
    /// Returns the text that will be in the file.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Saves the scene, unless another program changed its file.
    ///
    /// # Errors
    ///
    /// Returns an error when the file changed, cannot be read or cannot be written.
    pub fn save(&self, path: &ProjectPath) -> Result<Saved, SaveSceneError> {
        let is_known = || Ok::<_, SaveSceneError>(fingerprint(path.absolute())? == self.replaces);
        // The first look spares the work, and the last one is just before the file goes.
        if !is_known()? {
            return Err(SaveSceneError::ChangedOutside);
        }
        let (path, text) = (path.absolute(), self.text.as_bytes());
        match save_if(path, text, Access::LikeOtherFiles, is_known)? {
            Saving::Saved => Ok(self.saved()),
            Saving::Stopped => Err(SaveSceneError::ChangedOutside),
        }
    }

    /// Saves the scene over whatever is there. Only a person may decide that.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be written.
    pub fn save_over(&self, path: &ProjectPath) -> Result<Saved, SaveSceneError> {
        let text = self.text.as_bytes();
        wrensmith_project::save(path.absolute(), text, Access::LikeOtherFiles)?;
        Ok(self.saved())
    }

    fn saved(&self) -> Saved {
        Saved {
            moment: self.moment,
            fingerprint: Fingerprint::of(self.text.as_bytes()),
        }
    }
}

impl OpenScene {
    /// Returns what the file had when it was last read or saved, or nothing for a scene without
    /// a file.
    #[must_use]
    pub const fn fingerprint(&self) -> Option<Fingerprint> {
        self.disk
    }

    /// Takes the text at this moment, to save it on another thread.
    ///
    /// A gesture that goes on becomes another step, because this moment is a place to come back to.
    pub fn to_save(&mut self) -> ToSave {
        self.end_gesture();
        ToSave {
            text: self.document.write(),
            moment: self.moment(),
            replaces: self.disk,
        }
    }

    /// Notes that a save worked. Edits that came in the meantime stay unsaved.
    pub fn was_saved(&mut self, saved: Saved) {
        self.is_saved_at(saved.moment, saved.fingerprint);
    }

    /// Notes that the file is gone. The scene then counts as unsaved.
    pub fn file_is_gone(&mut self) {
        self.is_nowhere();
    }

    /// Keeps the scene when the file has something else, so that the next save replaces that.
    ///
    /// Only a person may decide this. `text` is what the file has now.
    pub fn keep_over(&mut self, text: &str) {
        self.is_nowhere();
        self.disk = Some(Fingerprint::of(text.as_bytes()));
    }
}
