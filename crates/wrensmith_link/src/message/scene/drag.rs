// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A drag in the view. The engine shows it, and the app makes one edit of it.

use serde::{Deserialize, Serialize};

use super::ThingNumber;
use crate::message::{Amount, HandleSpace, InputNumber, PathInProject, Point, Position, ThingMove};

/// Asks what the person drags since a press. The answer waits until something is new.
///
/// The app asks once for each press in the view and again after each answer, until the drag is over. So
/// the engine never says more than the app takes.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FollowDrag {
    /// The scene in the view.
    pub scene: PathInProject,
    /// The input with the press. A drag that is over already still counts.
    pub press: InputNumber,
    /// Whether this drag moves copies, because Shift was down with the press.
    pub with_copies: bool,
    /// The copies, after [`Dragged::Copy`]. They are in the scene already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copies: Option<Vec<ThingNumber>>,
}

/// What became of a drag.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Dragged {
    /// These things need copies, and the copies move from here on.
    Copy {
        /// The things, which stay where they are.
        things: Vec<ThingNumber>,
    },
    /// It goes on, and the things are here now.
    To {
        /// Every thing that moves by itself. What is inside one goes with it.
        places: Vec<ThingAt>,
    },
    /// The person let go.
    LetGo {
        /// The same as in [`Dragged::To`].
        places: Vec<ThingAt>,
    },
    /// The press was no drag, or the person called it off.
    Nothing {},
}

/// Where a thing stands in what it is in. A value that the drag does not change is left out.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ThingAt {
    /// The thing.
    pub thing: ThingNumber,
    /// Its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<[f32; 3]>,
    /// Its turn, as x, y, z and w.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<[f32; 4]>,
    /// Its size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f32; 3]>,
}

/// Says that a drag is over for the app. The view shows from now on what the scene has.
///
/// The edit of the drag came before this, when there is one.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EndDrag {
    /// The input with the press.
    pub press: InputNumber,
}

/// Asks where things come to stand when they move together. Nothing moves yet, because the app makes the
/// edit.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FindPlaces {
    /// The scene in the view.
    pub scene: PathInProject,
    /// The version of the scene that the app has.
    pub version: u64,
    /// The things. One that is inside another of them moves with that one.
    pub things: Vec<ThingNumber>,
    /// What happens to them.
    pub by: ThingMove,
    /// Whose axes count. The local ones are those of the last thing in the list.
    pub space: HandleSpace,
}

/// Asks for the places that things need inside another thing, so that they stay where they are in the world. Nothing
/// moves yet, because the app makes the edit.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FindPlacesIn {
    /// The scene in the view.
    pub scene: PathInProject,
    /// The version of the scene that the app has.
    pub version: u64,
    /// The things.
    pub things: Vec<ThingNumber>,
    /// What they go into, or nothing for the scene itself.
    pub inside: Option<ThingNumber>,
    /// They go into a new thing there, which stands in the middle of them.
    pub in_a_new_one: bool,
}

/// Asks on what a new thing stands in this place, such as on a cube that is there already.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FindGround {
    /// The scene in the view.
    pub scene: PathInProject,
    /// The place.
    pub at: Position,
}

/// The answer to [`FindGround`].
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[non_exhaustive]
pub struct FoundGround {
    /// The height of it, or nothing when nothing is there.
    pub height: Option<Amount>,
}

/// Asks where something new stands after a click in the view.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FindPlaceAt {
    /// The scene in the view.
    pub scene: PathInProject,
    /// The place in the view.
    pub at: Point,
}

/// The answer to [`FindPlaceAt`].
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[non_exhaustive]
pub struct FoundPlaceAt {
    /// On what was clicked, or nothing when nothing is there, such as in the sky.
    pub place: Option<Position>,
}

/// The answer to [`FindPlaces`] and [`FindPlacesIn`].
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[non_exhaustive]
pub struct FoundPlaces {
    /// The new places. What cannot move is left out.
    pub places: Vec<ThingAt>,
    /// What looks different there, because no turning and scaling gives it the same shape.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slanted: Vec<ThingNumber>,
    /// What cannot stay where it is, because something is scaled to nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<ThingNumber>,
    /// What is around their new place without a `Transform`, the nearest one first. The places are right only when
    /// these get one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without_transform: Vec<ThingNumber>,
    /// What has no `Transform` and keeps one of the things from moving, when all of them have to. Then nothing moves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without_place: Vec<ThingNumber>,
    /// Where the new thing stands in the one that it is in, when there is one.
    pub middle: Option<[f32; 3]>,
}
