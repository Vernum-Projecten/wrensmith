// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::ValueNow;
use crate::message::SceneText;
use crate::message::later::grows;

/// Asks what some types are, such as the parts of a thing.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DescribeTypes {
    /// The whole names of the types, such as `bevy_transform::components::transform::Transform`. The engine
    /// looks at the first 1,000.
    pub types: Vec<SceneText>,
}

/// The types of the question and every type inside them, each one once, as far as they fit into one message.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct DescribedTypes {
    /// The types, sorted by name. One that Bevy does not know is not there.
    pub types: Vec<TypeInfo>,
    /// The names of those that did not fit. Ask for them next.
    #[serde(default)]
    pub left: Vec<SceneText>,
}

/// What a type is.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TypeInfo {
    /// Its whole name.
    pub name: SceneText,
    /// What its values look like.
    pub kind: ValueKind,
    /// The value that it has when nobody says one. Without one, a file has to say every value of it.
    #[serde(default)]
    pub start: Option<ValueNow>,
    /// What its maker wrote about it in the code, in English and as Markdown.
    #[serde(default)]
    pub help: Option<SceneText>,
}

/// What the values of a type look like, and so which field fits them.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
#[serde(remote = "Self", rename_all = "snake_case")]
pub enum ValueKind {
    /// On or off.
    YesNo,
    /// A whole number.
    Whole(ValueLimits),
    /// A number with a fraction.
    Fraction,
    /// One letter.
    Letter,
    /// A text.
    Text,
    /// A length of time.
    Time,
    /// Another thing of the scene.
    Thing,
    /// A file, such as a picture.
    File {
        /// The type of what is in the file, when Bevy knows it.
        #[serde(default)]
        of: Option<SceneText>,
    },
    /// From one number to another.
    Range {
        /// The type of the numbers.
        of: SceneText,
        /// Whether the last number belongs to it.
        with_end: bool,
    },
    /// Values beside each other. It has none when being there is all that it does.
    Fields {
        /// The values, in their order.
        fields: Vec<FieldInfo>,
    },
    /// One of some choices.
    Choices {
        /// The choices, in their order.
        choices: Vec<ChoiceInfo>,
    },
    /// Nothing, or a value of another type.
    Optional {
        /// The other type.
        of: SceneText,
    },
    /// Any number of values of one type. A scene file has no way to write it.
    List {
        /// The type of each.
        of: SceneText,
    },
    /// Names with values. A scene file has no way to write it.
    Pairs {
        /// The type of the names.
        name: SceneText,
        /// The type of the values.
        value: SceneText,
    },
    /// Something else, such as a function or a kind of a later version.
    #[default]
    Other,
}

/// A value inside another one.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FieldInfo {
    /// Its name. Without one, the place in the list is what a file goes by.
    #[serde(default)]
    pub name: Option<SceneText>,
    /// Its type.
    pub of: SceneText,
    /// The limits that the game wrote beside it with `#[reflect(@0.0..=1.0)]`.
    #[serde(default)]
    pub limits: ValueLimits,
    /// What its maker wrote about it in the code, in English and as Markdown.
    #[serde(default)]
    pub help: Option<SceneText>,
}

/// One of some choices.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ChoiceInfo {
    /// Its name, such as `Perspective`.
    pub name: SceneText,
    /// The values that come with it.
    #[serde(default)]
    pub fields: Vec<FieldInfo>,
    /// What its maker wrote about it in the code, in English and as Markdown.
    #[serde(default)]
    pub help: Option<SceneText>,
}

/// Which numbers fit. They are texts, so that no digit gets lost.
///
/// Each one is a number that the type can hold, and never endless. `least` is at most `most`, and smaller than
/// `below`. `below` is only there for numbers with a fraction. Of a value with others inside it, such as a place,
/// the limits count for each number in it.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ValueLimits {
    /// The smallest one.
    #[serde(default)]
    pub least: Option<SceneText>,
    /// The largest one.
    #[serde(default)]
    pub most: Option<SceneText>,
    /// Every number has to be smaller than this one.
    #[serde(default)]
    pub below: Option<SceneText>,
}

grows!(
    ValueKind,
    Self::Other,
    [
        "yes_no", "whole", "fraction", "letter", "text", "time", "thing", "file", "range",
        "fields", "choices", "optional", "list", "pairs", "other",
    ]
);
