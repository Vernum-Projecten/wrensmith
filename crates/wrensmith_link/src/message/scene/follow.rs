// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene that the app holds, and the copy of it in the engine.

use std::fmt;

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{SceneText, ThingNumber};
use crate::message::PathInProject;

/// Gives the engine a scene for the view, in one or more pieces. The one in the view before goes
/// away with the last piece.
///
/// Ask for the pieces right after each other. The answer to the last one says that the scene is in the
/// view.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ShowScene {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The version of the scene, which [`ChangeShown`] goes on from.
    pub version: u64,
    /// Which piece this is. The first one is 0, and it begins anew.
    pub at: u32,
    /// How many pieces come behind this one.
    pub more: u32,
    /// The piece.
    pub piece: SceneBytes,
}

/// Tells the engine what is different in the scene in the view.
///
/// When its copy has another version, [`Refusal::OtherVersion`](crate::message::Refusal::OtherVersion)
/// is the answer, and the engine needs [`ShowScene`] again.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ChangeShown {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The version that the change is made for.
    pub from: u64,
    /// The version afterwards.
    pub to: u64,
    /// The change.
    pub change: SceneBytes,
}

/// Says that a scene closed. The view is empty then when it was in it, and nobody remembers what was
/// selected or where the camera stood.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ForgetScene {
    /// The file of the scene.
    pub scene: PathInProject,
}

/// Asks for the values around others, for an edit that sets a value inside one which the file leaves out.
///
/// Only the types of the game know what stands beside it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CompleteValues {
    /// The values, at most 10,000.
    pub values: Vec<ValueInside>,
    /// The scene of the things in `values`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<PathInProject>,
}

/// A value inside another one that the file leaves out.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ValueInside {
    /// The thing, when its file does not say all about the part, because another scene or another part can bring
    /// it along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<ThingNumber>,
    /// The type of the part.
    pub part: SceneText,
    /// The parts of the thing with this type, as they are written. Without one, the answer is a new part.
    pub parts: Vec<SceneText>,
    /// The way to the value, such as `translation.x`.
    pub field: SceneText,
    /// How many steps of that way lead to the value that is asked for. It is the part itself after none.
    pub outer: u32,
    /// The value at the end of the way. Nothing asks for the one that is there now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<SceneText>,
}

/// The values as a scene file needs them, in the order of the question. They leave out what the file can leave out.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CompletedValues {
    /// Nothing for one whose type is not known, or that does not fit.
    pub values: Vec<Option<SceneText>>,
}

/// A piece of a scene on its way to the engine, in the form of `wrensmith_scene`.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct SceneBytes(Vec<u8>);

impl SceneBytes {
    /// Takes the bytes out.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

impl From<Vec<u8>> for SceneBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

/// Shows how many there are, because this ends up in logs.
impl fmt::Debug for SceneBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SceneBytes({} bytes)", self.0.len())
    }
}

impl Serialize for SceneBytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(&self.0)
    }
}

impl<'de> Deserialize<'de> for SceneBytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Bytes;

        impl<'de> Visitor<'de> for Bytes {
            type Value = SceneBytes;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bytes")
            }

            fn visit_bytes<E>(self, bytes: &[u8]) -> Result<SceneBytes, E> {
                Ok(SceneBytes(bytes.to_vec()))
            }

            fn visit_byte_buf<E>(self, bytes: Vec<u8>) -> Result<SceneBytes, E> {
                Ok(SceneBytes(bytes))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<SceneBytes, A::Error> {
                let mut bytes = Vec::new();
                while let Some(byte) = list.next_element()? {
                    bytes.push(byte);
                }
                Ok(SceneBytes(bytes))
            }
        }

        deserializer.deserialize_byte_buf(Bytes)
    }
}
