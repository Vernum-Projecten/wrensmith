// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::NamedThing;
use crate::message::ThingNumber;

/// What in a scene looks or shines to one side, and with which camera the game starts.
///
/// A camera that stands in a model or in another scene counts as the thing of this scene that it is in.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Aims {
    /// The things that are a camera themselves.
    pub cameras: Vec<ThingNumber>,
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
