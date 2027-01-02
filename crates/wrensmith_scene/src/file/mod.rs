// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading, saving and recovering scenes. All of it waits for the disk.

pub(crate) mod kept;
mod recovery;

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::string::FromUtf8Error;

use sha2::{Digest as _, Sha256};
use wrensmith_bsn::{Limits, Mistake};
use wrensmith_project::{Access, ProjectPath, SaveError, Saving, save_in_project};

use crate::document::Document;
use crate::history::{OpenScene, StepId};
pub use recovery::{Belongs, InProject, RecoverError, Recovered, Recovery, SceneName};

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

impl ReadError {
    fn system(path: &Path, source: io::Error) -> Self {
        Self::System {
            path: path.to_owned(),
            source,
        }
    }

    fn is_missing(&self) -> bool {
        matches!(self, Self::System { source, .. } if source.kind() == io::ErrorKind::NotFound)
    }
}

/// Reads the text of a scene, for [`OpenScene::from_file`].
///
/// # Errors
///
/// Returns an error when the file cannot be read, is too large or is no text.
pub fn read(place: &ProjectPath) -> Result<String, ReadError> {
    let bytes = read_bytes(place)?;
    let path = place.absolute();
    String::from_utf8(bytes).map_err(|error| ReadError::NotText {
        path: path.to_owned(),
        line: wrong_line(&error),
    })
}

/// Returns the first line that is no text, counted from 1.
fn wrong_line(error: &FromUtf8Error) -> usize {
    let right = error.utf8_error().valid_up_to();
    let before = error.as_bytes().iter().take(right);
    before
        .filter(|byte| **byte == b'\n')
        .count()
        .saturating_add(1)
}

fn open(place: &ProjectPath) -> Result<File, ReadError> {
    let path = place.absolute();
    place.open().map_err(|source| match source.kind() {
        io::ErrorKind::IsADirectory | io::ErrorKind::InvalidInput => {
            ReadError::NotAFile(path.to_owned())
        }
        _ => ReadError::system(path, source),
    })
}

fn read_bytes(place: &ProjectPath) -> Result<Vec<u8>, ReadError> {
    let file = open(place)?;
    let path = place.absolute();
    let most = Limits::default().bytes;
    let mut bytes = Vec::new();
    let one_more = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    file.take(one_more)
        .read_to_end(&mut bytes)
        .map_err(|source| ReadError::system(path, source))?;
    if bytes.len() > most {
        return Err(ReadError::TooLarge(path.to_owned()));
    }
    Ok(bytes)
}

/// What the file of a scene may hold without a change by another program: what the scene last read
/// or wrote, and what it is writing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Known(Vec<Option<Fingerprint>>);

impl Known {
    fn has(&self, found: Option<Fingerprint>) -> bool {
        self.0.contains(&found)
    }
}

/// What a look at the file of an open scene found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Look {
    /// It has what it had.
    Same,
    /// Another program changed it. This is the text for [`OpenScene::read_again`].
    Changed(String),
    /// Another program made something of it that is no text in UTF-8.
    NoText {
        /// The first line that is wrong, counted from 1.
        line: usize,
        /// What it has now, for [`OpenScene::keep_over`].
        fingerprint: Fingerprint,
    },
    /// Another program made it larger than a scene may be.
    TooLarge(Fingerprint),
    /// It is gone.
    Gone,
}

/// Looks whether the file of a scene is still what it was.
///
/// `known` comes from [`OpenScene::known`].
///
/// # Errors
///
/// Returns an error when the file is there and cannot be read.
pub fn look(place: &ProjectPath, known: &Known) -> Result<Look, ReadError> {
    let bytes = match read_bytes(place) {
        Ok(bytes) => bytes,
        Err(ReadError::TooLarge(_)) => {
            return Ok(match fingerprint(place)? {
                Some(fingerprint) => Look::TooLarge(fingerprint),
                None => Look::Gone,
            });
        }
        Err(error) if error.is_missing() => return Ok(Look::Gone),
        Err(error) => return Err(error),
    };
    let fingerprint = Fingerprint::of(&bytes);
    if known.has(Some(fingerprint)) {
        return Ok(Look::Same);
    }
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Look::Changed(text),
        Err(error) => Look::NoText {
            line: wrong_line(&error),
            fingerprint,
        },
    })
}

/// Returns the fingerprint of a file, or nothing when it is not there.
///
/// It takes a file of any size, because a save can replace one that is no scene.
fn fingerprint(place: &ProjectPath) -> Result<Option<Fingerprint>, ReadError> {
    let compute = || {
        let mut file = open(place)?;
        let (mut hash, mut piece) = (Sha256::new(), vec![0; 64 << 10]);
        loop {
            match file.read(&mut piece) {
                Ok(0) => return Ok(Fingerprint(hash.finalize().into())),
                Ok(length) => hash.update(piece.get(..length).unwrap_or_default()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(source) => return Err(ReadError::system(place.absolute(), source)),
            }
        }
    };
    match compute() {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.is_missing() => Ok(None),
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
    text: String,
    /// What the file has, as far as the scene knows.
    replaces: Known,
    /// What the scene hears when it worked.
    pub(crate) saved: Saved,
}

/// A save that worked, for [`OpenScene::was_saved`].
#[derive(Clone, Copy, Debug)]
pub struct Saved {
    /// The last step in the text.
    pub(crate) moment: StepId,
    /// The newest step with work of another program in the text.
    pub(crate) others: Option<StepId>,
    /// Which save of the scene it is.
    pub(crate) number: u64,
    pub(crate) fingerprint: Fingerprint,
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
            Saving::Saved => Ok(self.saved),
            Saving::Stopped => Err(SaveSceneError::ChangedOutside),
        }
    }
}

impl OpenScene {
    /// Returns what the file may hold, for [`look`]. A save counts from the moment it was taken.
    #[must_use]
    pub fn known(&self) -> Known {
        // The person has to choose before anything writes over the work of another program. A save on its way can have
        // that work too.
        if self.lacks_work_of_others() {
            return Known(Vec::new());
        }
        let saving = self.saving.iter().filter(|save| !self.lacks(save.others));
        let saving = saving.map(|save| Some(save.fingerprint));
        Known(std::iter::once(self.disk).chain(saving).collect())
    }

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
        };
        // One that may replace nothing is refused, so the file never has it from us.
        if !replaces.0.is_empty() {
            self.saving.push(saved);
        }
        ToSave {
            text,
            replaces,
            saved,
        }
    }

    /// Notes that a save worked. Edits that came in the meantime stay unsaved.
    ///
    /// A save that was taken before one that worked already says nothing about the file any more.
    pub fn was_saved(&mut self, mut saved: Saved) {
        if saved.number < self.first_save {
            return;
        }
        // The list can have dropped the oldest steps in the meantime.
        let waiting = self.saving.iter().find(|save| save.number == saved.number);
        saved.others = waiting.map_or(saved.others, |save| save.others);
        self.first_save = saved.number.saturating_add(1);
        self.saving.retain(|save| save.number > saved.number);
        self.is_saved_at(saved);
    }

    /// Notes that the file is gone. The scene then counts as unsaved. When the file comes back
    /// before the next edit, [`OpenScene::read_again`] takes what it has.
    pub fn file_is_gone(&mut self) {
        self.is_nowhere();
    }

    /// Keeps the scene when the file has something else, so that the next save replaces that.
    ///
    /// Only a person may decide this. `now` is what the file has: [`Fingerprint::of`] the text that
    /// [`look`] found, or the fingerprint that it gave for something that is no scene.
    pub fn keep_over(&mut self, now: Fingerprint) {
        self.is_nowhere();
        (self.disk, self.went_at) = (Some(now), None);
    }
}

#[cfg(test)]
mod with_others;

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;

    use wrensmith_project::ProjectRoot;

    use super::{Fingerprint, SaveSceneError};
    use crate::history::OpenScene;

    /// No edit gives such a text. If one ever does, the file has to stay.
    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a failed assertion ends the test"
    )]
    fn a_text_that_is_no_scene_never_replaces_the_file() -> Result<(), Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let project = ProjectRoot::open(folder.path())?;
        let place = project.resolve("a.bsn")?;
        let old = "#A\nvillage::Door(1)\n";
        fs::write(place.absolute(), old)?;
        let mut scene = OpenScene::from_file(old)?;
        let mut to_save = scene.to_save();
        to_save.text = "#A\nvillage::Door { 0: 1 }\n".to_owned();
        to_save.saved.fingerprint = Fingerprint::of(to_save.text.as_bytes());
        match to_save.save(&place) {
            Err(SaveSceneError::NotReadable(mistake)) => assert_eq!(mistake.line, 2),
            other => panic!("{other:?}"),
        }
        assert_eq!(fs::read_to_string(place.absolute())?, old);
        assert_eq!(
            fs::read_dir(folder.path())?.count(),
            1,
            "nothing is left beside it"
        );
        Ok(())
    }
}
