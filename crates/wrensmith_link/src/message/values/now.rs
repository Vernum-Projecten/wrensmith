// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use crate::message::later::grows;
use crate::message::{PathInProject, SceneText, ThingNumber};

/// Asks for every value of a thing in the view, also those that its file leaves out.
///
/// The answer comes after Bevy worked out what follows from the last edit, such as the place in the world.
/// When the view has another version, [`Refusal::OtherVersion`](crate::message::Refusal::OtherVersion) is the
/// answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ReadValues {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The version of the scene.
    pub version: u64,
    /// The thing.
    pub thing: ThingNumber,
}

/// The values of a thing.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct ThingValues {
    /// Its parts. Those of the scene come first, in their order, and the others follow by name.
    pub parts: Vec<PartNow>,
    /// The parts in the file that the view does not have. They stay in the file as they are.
    pub left_out: Vec<LeftOutPart>,
    /// The single values in the file that do not fit, each with its place and the reason. They stay in the
    /// file too, and `parts` has what the game uses for them.
    pub misfits: Vec<SceneText>,
}

/// A part of a thing as it is now.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PartNow {
    /// The whole name of its type, for [`DescribeTypes`](super::DescribeTypes).
    pub name: SceneText,
    /// Why it is there.
    pub from: PartFrom,
    /// Its value.
    pub value: ValueNow,
}

/// Why a thing has a part.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
#[serde(remote = "Self", rename_all = "snake_case")]
pub enum PartFrom {
    /// The file of the scene says so.
    File,
    /// Another scene brings it, which the thing starts from.
    OtherScene,
    /// Other parts of the thing need it. The names are the whole ones of their types.
    Parts(Vec<SceneText>),
    /// Bevy or the game gave it to the thing while it ran, or a later version knows more.
    #[default]
    Program,
}

/// A value as it is now.
///
/// What is inside stands in the order of [`FieldInfo`](super::FieldInfo).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
#[serde(remote = "Self", rename_all = "snake_case")]
pub enum ValueNow {
    /// One value, as a scene file writes it.
    One(SceneText),
    /// The values inside.
    Fields(Vec<Self>),
    /// The choice, and the values that come with it.
    Choice {
        /// The name of the choice. An optional value has `None` and `Some`.
        name: SceneText,
        /// The values.
        #[serde(default)]
        values: Vec<Self>,
    },
    /// Another thing. It has no number when it is none of the scene, or when there is none.
    Thing(Option<ThingNumber>),
    /// How many values a list has.
    Many(u64),
    /// A value that no scene file can hold.
    Locked {
        /// Why that is so.
        why: WhyLocked,
        /// How Bevy describes the value, or the beginning of that.
        #[serde(default)]
        text: SceneText,
    },
    /// A value of a later version.
    #[default]
    Unknown,
}

/// Why a value cannot be written in a scene file.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
#[serde(remote = "Self", rename_all = "snake_case")]
pub enum WhyLocked {
    /// The type offers no way to write it.
    NoText,
    /// It is no number, or has no end.
    NoNumber,
    /// The game made it while it ran, and no file has it.
    MadeByGame,
    /// It lies too deep in others, or the answer gets too large with it.
    TooMuch,
    /// A reason of a later version.
    #[default]
    Unknown,
}

/// A part that the view does not have.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LeftOutPart {
    /// Its name in the file.
    pub name: SceneText,
    /// Why it is left out.
    pub why: WhyLeftOut,
}

/// Why the view does not have a part of a file.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
#[serde(remote = "Self", rename_all = "snake_case")]
pub enum WhyLeftOut {
    /// Neither Bevy nor the game has a type with this name.
    UnknownType,
    /// The type is there, and it is no part of a thing.
    NoPart,
    /// It is a template, which only the game can use.
    Template,
    /// A reason of a later version.
    #[default]
    Unknown,
}

grows!(
    PartFrom,
    Self::Program,
    ["file", "other_scene", "parts", "program"]
);

grows!(
    ValueNow,
    Self::Unknown,
    [
        "one", "fields", "choice", "thing", "many", "locked", "unknown"
    ]
);

grows!(
    WhyLocked,
    Self::Unknown,
    [
        "no_text",
        "no_number",
        "made_by_game",
        "too_much",
        "unknown"
    ]
);

grows!(
    WhyLeftOut,
    Self::Unknown,
    ["unknown_type", "no_part", "template", "unknown"]
);
