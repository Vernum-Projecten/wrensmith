// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::ComparedMoment;
use super::{SceneText, StepNumber, ThingNumber, UnixMillis};
use crate::message::PathInProject;

/// Asks how a scene that is open stands.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LookAtScene {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// Saves a scene. The person can work on meanwhile, and what comes then stays unsaved.
///
/// When another program changed the file, nothing is written and
/// [`Refusal::FileChanged`](crate::message::Refusal::FileChanged) is the answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SaveScene {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// Says what the person wants when another program changed the file of a scene and there are unsaved
/// edits, or when the file is no scene any more. See [`SceneState::file`].
///
/// It works with the newest content of the file, unless it says which one the person saw.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AnswerFileChange {
    /// The file of the scene.
    pub scene: PathInProject,
    /// What the person chose.
    pub answer: FileAnswer,
    /// What the person saw of both. With another content of one of them the answer is
    /// [`Refusal::CompareAgain`](crate::message::Refusal::CompareAgain).
    pub seen: Option<ComparedMoment>,
}

/// Which of the two counts when both the file and the scene changed.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FileAnswer {
    /// The scene becomes what the file has. That is a step, and undo brings the edits back.
    TakeFile,
    /// The scene stays, and the next save replaces the file.
    KeepScene,
}

/// How a scene stands.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct SceneState {
    /// A number that changes with every change of the scene or its list of undo.
    pub revision: u64,
    /// How many things it has, with those inside others.
    pub things: u32,
    /// Whether it has edits that its file does not have. Undo back to the last save ends that.
    pub is_unsaved: bool,
    /// The step that [`Undo`](super::Undo) would take back.
    pub undo: Option<StepNumber>,
    /// The step that [`Redo`](super::Redo) would do again.
    pub redo: Option<StepNumber>,
    /// What the engine saw at its file.
    pub file: SceneFile,
    /// Whether its unsaved edits came back after a crash, until they are saved.
    pub came_back: bool,
    /// When its file was written last, by whatever program, as the system says.
    ///
    /// It is nothing when there is no file or the disk tells no time. [`SceneFile::Gone`] says which. The
    /// clock of a disk on the network can be another one, so this can also be a moment that did not come yet.
    pub saved_at: Option<UnixMillis>,
}

impl SceneState {
    /// The state of a scene that nobody edited yet.
    #[must_use]
    pub const fn new(revision: u64) -> Self {
        Self {
            revision,
            things: 0,
            is_unsaved: false,
            undo: None,
            redo: None,
            file: SceneFile::Known,
            came_back: false,
            saved_at: None,
        }
    }
}

/// What the engine saw at the file of a scene that is open.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SceneFile {
    /// It has what the scene read or wrote last.
    Known,
    /// Another program changed it, and there are unsaved edits. Ask the person, and answer with
    /// [`AnswerFileChange`].
    Changed,
    /// Another program made something of it that is no scene. It may still be writing. The person
    /// can answer [`FileAnswer::KeepScene`].
    NoScene {
        /// The first line that is wrong, counted from 1, when it is known.
        line: Option<u32>,
    },
    /// It is not there. A save makes it again.
    Gone,
    /// The system does not give it, so nobody knows.
    Unknown,
}

/// What is different in a scene. Follow it in this order.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct SceneChanges {
    /// Whether too much changed to name it, or the scene just came into the engine. Then the lists
    /// are empty, and everything has to be read again.
    pub everything: bool,
    /// Every new thing, also those inside another new one. A thing comes after the one it is in.
    pub added: Vec<ThingNumber>,
    /// The things that have another place. What is in them came along, and is not named.
    pub moved: Vec<ThingNumber>,
    /// The parts that differ, for the things that were there before and still are.
    pub parts: Vec<ThingParts>,
    /// Every thing that is gone, also those that were inside another one.
    pub removed: Vec<ThingNumber>,
}

impl SceneChanges {
    /// Says that everything has to be read again.
    #[must_use]
    pub fn everything() -> Self {
        Self {
            everything: true,
            ..Self::default()
        }
    }

    /// Whether only the state of the scene changed, such as after a save.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        !self.everything
            && self.added.is_empty()
            && self.moved.is_empty()
            && self.parts.is_empty()
            && self.removed.is_empty()
    }
}

/// The parts of a thing that differ.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ThingParts {
    /// The thing.
    pub thing: ThingNumber,
    /// The keys of the parts. One that is new or gone has its key here too, and `#` is the name.
    pub keys: Vec<SceneText>,
}
