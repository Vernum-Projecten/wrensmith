// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::NamedThing;
use crate::message::{PixelSize, Text, ThingNumber};

/// What a player sees of a camera when the game starts.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CameraInGame {
    /// The camera.
    pub thing: ThingNumber,
    /// Its name, when it has one.
    #[serde(default)]
    pub name: Option<Text>,
    /// Whether it is switched on.
    pub is_on: bool,
    /// The camera right below it, when it draws over another one in the window.
    #[serde(default)]
    pub over: Option<NamedThing>,
    /// The camera right above it, when one draws over it in the whole window.
    #[serde(default)]
    pub under: Option<NamedThing>,
    /// Where it draws.
    #[serde(default)]
    pub draws: DrawsIn,
    /// How large its part of the window is, when it draws in one.
    #[serde(default)]
    pub part: Option<PixelSize>,
}

/// Where a camera draws in the game.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DrawsIn {
    /// In the whole window.
    #[default]
    Window,
    /// In a part of the window, as for two players beside each other.
    PartOfWindow,
    /// Into an image, or in another window.
    Elsewhere,
    /// Somewhere that this version does not know.
    #[serde(other)]
    Unknown,
}

impl CameraInGame {
    /// Returns a camera that is switched on and has the window for itself.
    #[must_use]
    pub const fn new(thing: ThingNumber) -> Self {
        Self {
            thing,
            name: None,
            is_on: true,
            over: None,
            under: None,
            draws: DrawsIn::Window,
            part: None,
        }
    }
}

/// What in a scene looks or shines to one side, and with which camera the game starts.
///
/// A camera that stands in a model or in another scene counts as the thing of this scene that it is in.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Aims {
    /// The things that are a camera themselves.
    pub cameras: Vec<CameraInGame>,
    /// The things that are a light with a direction.
    pub lights: Vec<ThingNumber>,
    /// The camera that the game starts with: the lowest one that is switched on and draws in the window. Code of the
    /// game can choose another one. There is none when nobody can say which one is lowest.
    #[serde(default)]
    pub first: Option<ThingNumber>,
    /// Two cameras that are switched on, draw in the window and have the same order. Bevy can draw either of them over
    /// the other one. It is the same thing twice when both are in one model.
    #[serde(default)]
    pub same_order: Option<[NamedThing; 2]>,
    /// Whether the scene has cameras for the window and none of them is switched on. It is not said when the scene has
    /// a component that is not of Bevy, because that can switch one on or bring another one.
    #[serde(default)]
    pub all_off: bool,
}
