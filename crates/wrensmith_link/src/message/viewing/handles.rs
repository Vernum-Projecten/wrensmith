// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{Amount, Position};
use crate::message::{PathInProject, SceneAuthor, ThingNumber};

/// What the handles in the view do.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HandleTool {
    /// Nothing. A click only selects.
    #[default]
    Select,
    /// They move things.
    Move,
    /// They turn things.
    Turn,
    /// They make things larger and smaller.
    Scale,
    /// A tool that this version does not know.
    #[serde(other)]
    Unknown,
}

/// Which axes the handles follow. Scaling always follows the axes of the thing.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HandleSpace {
    /// The axes of the world.
    #[default]
    World,
    /// The axes of the thing that was selected last.
    Local,
    /// Axes that this version does not know.
    #[serde(other)]
    Unknown,
}

/// The steps in which the handles move things while snapping is on.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct SnapSteps {
    /// In units of the scene.
    pub distance: Amount,
    /// In degrees.
    pub angle: Amount,
    /// As a part of the full size.
    pub scale: Amount,
}

impl Default for SnapSteps {
    /// Half a metre, 15 degrees and a tenth.
    fn default() -> Self {
        let amount = |number| Amount::new(number).unwrap_or_default();
        Self {
            distance: amount(0.5),
            angle: amount(15.0),
            scale: amount(0.1),
        }
    }
}

/// Moves, turns or scales things of a scene together, as one step of undo. The handles do the same.
///
/// A thing that is in another one of the list moves with that one, and only once.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MoveThings {
    /// The file of the scene. It has to be the one in the view.
    pub scene: PathInProject,
    /// The things.
    pub things: Vec<ThingNumber>,
    /// What happens to them.
    pub by: ThingMove,
    /// Whose axes count. The local ones are those of the last thing in the list.
    pub space: HandleSpace,
    /// Who does it.
    pub author: SceneAuthor,
    /// Moves with the same number are one step, as while a key stays down. It counts as in
    /// [`SceneCommand::gesture`](crate::message::SceneCommand::gesture).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gesture: Option<u64>,
}

/// How things move.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ThingMove {
    /// By a distance along each axis.
    Move(Position),
    /// Around an axis through the middle of the things.
    Turn {
        /// The direction of the axis. Its length does not count.
        axis: Position,
        /// How far, against the clock when the axis points at you.
        degrees: Amount,
    },
    /// By a factor for each axis of each thing, away from the middle of the things.
    Scale(Position),
    /// Straight down until each thing stands on what is below it, or at the height 0 when nothing is. The lowest one
    /// goes first. A thing that stands partly in the ground goes up.
    ToTheGround {},
    /// To where the view looks from, and in the same direction. It is for one thing, such as a camera. A view without
    /// depth has no such place, and then it goes so far away that it sees as much from top to bottom. In a flat scene it
    /// keeps its turn and its Z.
    ToTheView {},
    /// To this place in what it is in, such as one from [`Event::CameraMoved`](crate::message::Event::CameraMoved). What
    /// is left out stays. It is for one thing, and needs no view.
    To {
        /// The place.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        translation: Option<[f32; 3]>,
        /// The turn, as x, y, z and w.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rotation: Option<[f32; 4]>,
        /// What the thing is in that has no `Transform`, as the engine says it. Each of them gets one, because nothing
        /// reaches through it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        without_transform: Vec<ThingNumber>,
    },
    /// Beside each other. When one of the things has no place, none moves.
    LineUp(LineUp),
}

/// How things come to stand beside each other.
///
/// Left and right are those of the view, along the nearest axis of the world. Up is the Y axis, except in a view straight
/// from the top or the bottom, which shows another one upwards.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LineUp {
    /// The left edge of each comes to the one that is furthest to the left.
    Left,
    /// The middle of each comes to the middle between the outermost edges at the left and the right.
    Centre,
    /// The right edge of each comes to the one that is furthest to the right.
    Right,
    /// The upper edge of each comes to the highest one.
    Top,
    /// The middle of each comes to the middle between the highest and the lowest edge.
    Middle,
    /// The lower edge of each comes to the lowest one.
    Bottom,
    /// The gaps between them become equal, along the axis on which they are furthest apart. The outer two stay. With
    /// fewer than three nothing moves.
    EvenGaps,
    /// Each gets the turn of the last one in the list, where it stands.
    SameTurn,
    /// A way that this version does not know.
    #[serde(other)]
    Unknown,
}
