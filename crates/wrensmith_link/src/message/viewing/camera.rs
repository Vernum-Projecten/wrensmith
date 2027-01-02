// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{Amount, Position};
use crate::message::ThingNumber;

/// Moves the camera of the view. The scene stays as it is, and so does its list of undo.
///
/// The answer comes when the move begins. The view gets there in a moment, and
/// [`Event::ViewChanged`](crate::message::Event::ViewChanged) tells of the way.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MoveCamera {
    /// Where it goes.
    pub to: CameraMove,
    /// The number that the app gives it, which goes up with each question for the view. Only the app asks this. An AI
    /// tool that asks it later needs a number of the app.
    pub number: u64,
}

/// A way to move the camera of the view.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CameraMove {
    /// So near to what is selected that it fills the view. Without a selection, to everything.
    Selection,
    /// So near to these things that they fill the view.
    Things(Vec<ThingNumber>),
    /// So far away that the whole scene is in the view.
    Everything,
    /// To one of the straight sides, or back to the free look.
    Side(ViewSide),
    /// To this place.
    Stand(CameraStand),
    /// To where it was, at once and without a way. For a view that comes back after a crash.
    Return(CameraPlace),
    /// Around what it looks at, in degrees.
    Orbit {
        /// To the right around the vertical axis.
        right: Amount,
        /// Up. It stops when the camera is right above.
        up: Amount,
    },
    /// Sideways, in pixels at the depth of what it looks at.
    Pan {
        /// To the right.
        right: Amount,
        /// Up.
        up: Amount,
    },
    /// Nearer to what it looks at. 2 halves the distance, and 0.5 doubles it.
    Zoom {
        /// How many times larger things get.
        factor: Amount,
    },
    /// Through this camera of the scene, with its place and its lens. It goes along with every move after that, in the
    /// picture only, and [`Event::CameraMoved`](crate::message::Event::CameraMoved) says each place where it comes to
    /// rest. A locked one stays, and the view with it. Every other way to a place leaves the camera first.
    Through(ThingNumber),
    /// Back to where the view looked before that.
    Back {},
}

/// Where a camera stands, and the place that it looks at.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct CameraStand {
    /// The place of the camera.
    pub at: Position,
    /// The place in the middle of the view. It has to be another one.
    pub target: Position,
}

/// All that it takes to look at a scene again as before, as
/// [`ViewState`](super::ViewState) says it.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct CameraPlace {
    /// Where the camera stands, and what it looks at.
    pub camera: CameraStand,
    /// The side from which it looks.
    pub side: ViewSide,
    /// The units of the scene from the top of the view to the bottom, at what it looks at.
    pub height: Amount,
}

/// The side from which the view shows a scene.
///
/// The straight ones have no depth, so things of the same size are as large far away as near.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ViewSide {
    /// Any direction, with depth.
    #[default]
    Free,
    /// From above, with the X axis to the right and the Z axis down.
    Top,
    /// From below.
    Bottom,
    /// Against the Z axis, as a camera without a turn looks.
    Front,
    /// Along the Z axis.
    Back,
    /// Against the X axis.
    Right,
    /// Along the X axis.
    Left,
    /// A side that this version does not know.
    #[serde(other)]
    Unknown,
}
