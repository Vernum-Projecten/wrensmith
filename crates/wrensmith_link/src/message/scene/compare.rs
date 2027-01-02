// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{SceneText, ThingNumber};
use crate::message::PathInProject;

/// Asks what is different between a scene with unsaved edits and its file, after another program changed the file. See
/// [`SceneFile::Changed`](super::SceneFile::Changed). Nothing changes.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CompareWithFile {
    /// The file of the scene.
    pub scene: PathInProject,
    /// What was chosen so far. A choice can bring another clash, as when two things go into each other.
    pub chosen: Vec<ChosenSide>,
}

/// Takes the changes of the file beside those of the scene, as one step that can be undone. Nothing is written.
///
/// When the scene or the file is another one than in the comparison, or a choice is missing,
/// [`Refusal::CompareAgain`](crate::message::Refusal::CompareAgain) is the answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct KeepBoth {
    /// The file of the scene.
    pub scene: PathInProject,
    /// What was compared.
    pub moment: ComparedMoment,
    /// Which of the two counts where both changed the same.
    pub chosen: Vec<ChosenSide>,
}

/// The scene and the file of a comparison.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ComparedMoment {
    /// The version of the scene, as in [`SceneState::revision`](super::SceneState::revision).
    pub revision: u64,
    /// A text that stands for the contents of the file.
    pub file: String,
}

/// The two that changed a scene.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[expect(clippy::exhaustive_enums, reason = "there are only these two")]
pub enum ChangedBy {
    /// The open scene.
    Yours,
    /// The file.
    File,
}

/// What a change of a thing is about.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChangedTopic {
    /// Whether the thing is there.
    Exists,
    /// What it is in.
    Place,
    /// The order of the list that it is in.
    Order,
    /// What it is called.
    Name,
    /// A whole part.
    Part {
        /// Its key, such as `village::House`.
        part: SceneText,
    },
    /// One value of a part.
    Value {
        /// The key of the part.
        part: SceneText,
        /// The way to the value, such as `translation`.
        field: SceneText,
    },
}

/// Which of the two counts for something that both changed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ChosenSide {
    /// The thing of the [`FoundClash`].
    pub thing: ThingNumber,
    /// What both changed about it.
    pub topic: ChangedTopic,
    /// Which one counts.
    pub side: ChangedBy,
    /// [`FoundClash::seen`]. With other contents the choice no longer counts.
    pub seen: u64,
}

/// What is different between a scene and its file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ComparedScene {
    /// What was compared, for [`KeepBoth`].
    pub moment: ComparedMoment,
    /// What the scene changed since both were the same.
    pub yours: Vec<FoundDifference>,
    /// What the file changed since then.
    pub file: Vec<FoundDifference>,
    /// What both changed in another way.
    pub clashes: Vec<FoundClash>,
    /// The file still has changes that somebody undid here. Keeping both brings them back.
    pub brings_back: bool,
}

/// What tells a thing from others with the same name. It is empty when there are none.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ToldApart {
    /// The names of what it is in, as far up as it takes, such as `Farm › Barn`.
    pub inside: Option<SceneText>,
    /// Its number among those that are in the same, counted from 1.
    pub number: Option<u32>,
}

/// A thing that one of the two changed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FoundDifference {
    /// The thing in the scene. Nothing when only the file has it.
    pub thing: Option<ThingNumber>,
    /// What it is called there.
    pub name: Option<SceneText>,
    /// What tells it from others with that name.
    pub apart: ToldApart,
    /// The thing that it is in, or itself, when the other one deleted that. The [`FoundClash`] about that thing decides
    /// about this change too.
    pub goes_with: Option<ThingNumber>,
    /// What happened to it.
    pub what: WhatChanged,
}

/// How a thing is different.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum WhatChanged {
    /// It is new, with everything in it.
    Added,
    /// It is gone, with everything in it.
    Deleted,
    /// Something about it changed.
    Changed {
        /// What.
        changes: Vec<FoundChange>,
    },
}

/// What is different about a thing.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FoundChange {
    /// What it is about.
    pub topic: ChangedTopic,
    /// What it was, as it stands in a file. A place is the name of what it is in.
    pub was: Option<SceneText>,
    /// What it is now.
    pub now: Option<SceneText>,
}

/// Something that both changed in another way.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FoundClash {
    /// The thing. It can be gone from the scene.
    pub thing: ThingNumber,
    /// What it is called.
    pub name: Option<SceneText>,
    /// What tells it from others with that name.
    pub apart: ToldApart,
    /// What both changed about it.
    pub topic: ChangedTopic,
    /// What it was.
    pub was: Option<SceneText>,
    /// What it is in the scene. Nothing when it is gone.
    pub yours: Option<SceneText>,
    /// What it is in the file. Nothing when it is gone.
    pub file: Option<SceneText>,
    /// What the thing may be called in the file, when it is gone there and a new one like it came. When the scene counts,
    /// both are there.
    pub renamed_to: Option<SceneText>,
    /// The one with a name that no value can find, because another thing has it, while a new value of the other one
    /// points to this one.
    pub not_found_with: Option<ChangedBy>,
    /// Which of the two was chosen.
    pub chosen: Option<ChangedBy>,
    /// Tells these contents from others.
    pub seen: u64,
}
