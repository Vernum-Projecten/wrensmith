// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{SceneAuthor, SceneText, StepNumber, ThingHolder, ThingNumber};
use crate::message::{PathInProject, Text};

/// Asks for the things of one list in a scene, such as the ones at the top.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ListThings {
    /// The file of the scene.
    pub scene: PathInProject,
    /// Whose things.
    pub of: ThingHolder,
    /// How many to pass over.
    #[serde(default)]
    pub from: u32,
    /// The most to return. The engine returns at most 1,000.
    pub most: u32,
}

/// Some things of a list, in the order of the file.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Things {
    /// The things.
    pub things: Vec<ThingInfo>,
    /// How many the list has.
    pub all: u32,
}

/// What a tree shows of a thing.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ThingInfo {
    /// The thing.
    pub thing: ThingNumber,
    /// The name that the game gives it.
    #[serde(default)]
    pub name: Option<SceneText>,
    /// The keys of its parts, such as `village::House`, in the order of the file.
    #[serde(default)]
    pub parts: Vec<SceneText>,
    /// Its lists of other things.
    #[serde(default)]
    pub lists: Vec<RelatedInfo>,
}

/// Asks for everything in a scene at once, for its tree.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ReadTree {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// A thing in the tree of its scene.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ThingInTree {
    /// How many things it is in. It is in the last one before it that has one less.
    pub depth: u32,
    /// The thing.
    pub info: ThingInfo,
}

/// A list of things that belong to another thing.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RelatedInfo {
    /// The type of the relationship, such as `bevy_ecs::hierarchy::Children`.
    pub relationship: SceneText,
    /// How many things are in it.
    pub things: u32,
}

/// Asks for everything that stands in a thing.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ReadThing {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The thing.
    pub thing: ThingNumber,
}

/// A thing as it stands in its file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ThingContent {
    /// Its name and its lists. The keys are in `parts`.
    pub thing: ThingInfo,
    /// What it is in.
    pub holder: ThingHolder,
    /// Its parts with their values. A later part goes over an earlier one with the same key.
    pub parts: Vec<PartInfo>,
    /// The version of the scene for [`ReadValues`](crate::message::ReadValues), when it is the one in front.
    #[serde(default)]
    pub version: Option<u64>,
}

/// A component, a template, another scene or a name.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PartInfo {
    /// What a command calls it.
    pub key: SceneText,
    /// The part as it is written, without its comments.
    pub text: SceneText,
}

/// Asks for the text of things, to put them somewhere else.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CopyThings {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The things. One that is inside another of them comes with it.
    pub things: Vec<ThingNumber>,
}

/// The text of some things, for the clipboard.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct CopiedThings {
    /// What [`SceneEdit::Paste`](super::SceneEdit::Paste) takes. It is empty when there was nothing
    /// to copy.
    pub text: SceneText,
}

/// Asks for the list of undo of a scene.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ListSteps {
    /// The file of the scene.
    pub scene: PathInProject,
    /// How many to pass over, from the newest on.
    #[serde(default)]
    pub from: u32,
    /// The most to return. The engine returns at most 1,000.
    pub most: u32,
}

/// Some steps of a list of undo.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Steps {
    /// The steps, from the newest to the oldest. Those that were taken back come first.
    pub steps: Vec<StepInfo>,
    /// How many the list has.
    pub all: u32,
}

/// A step in the list of undo.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StepInfo {
    /// Its identity, for [`GoToStep`](super::GoToStep).
    pub step: StepNumber,
    /// What it did, such as `set-value`. The app has a text for each one.
    pub name: Text,
    /// Who made it.
    pub author: SceneAuthor,
    /// How many things it is about.
    pub things: u32,
    /// The name of the first one.
    #[serde(default)]
    pub subject: Option<Text>,
    /// The part and the value that it is about, such as `Transform.translation.x`.
    #[serde(default)]
    pub detail: Option<Text>,
    /// Whether it counts now. One that was taken back does not.
    pub is_done: bool,
}
