// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use crate::message::ThingNumber;

use super::{Amount, CameraStand, HandleSpace, HandleTool, Position, SnapSteps, ViewSide};

/// Asks how the view stands.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ReadView {}

/// Changes how the view shows a scene and what the mouse does in it. All of it stays when another
/// scene comes into the view.
///
/// Nothing changes when one of the changes cannot be done.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ChangeView {
    /// The changes, in order.
    pub changes: Vec<ViewChange>,
    /// The number that the app gives it, which goes up with each question for the view. Only the app asks this. An AI
    /// tool that asks it later needs a number of the app.
    pub number: u64,
}

/// One change of the view.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ViewChange {
    /// What the handles do.
    Tool(HandleTool),
    /// Which axes the handles follow.
    Space(HandleSpace),
    /// Whether the handles move in steps.
    Snaps(bool),
    /// How large these steps are. Each one has to be more than 0.
    Steps(SnapSteps),
    /// How the surfaces look.
    Shading(Shading),
    /// Shows or hides what helps to edit, or the sky.
    Helper {
        /// What.
        kind: HelperKind,
        /// Whether it shows.
        shown: bool,
    },
    /// How fast the camera flies, in units of the scene in a second. It has to be more than 0.
    Speed(Amount),
    /// Whether the camera looks down when the pointer goes up while it flies, as in an aeroplane.
    UpIsDown(bool),
}

/// How the surfaces in the view look.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Shading {
    /// With the lights of the scene, as in the game.
    #[default]
    Lit,
    /// In their own colours, without light or shadow.
    Unlit,
    /// In their own colours, with the edges of every triangle.
    Wireframe,
    /// A look that this version does not know.
    #[serde(other)]
    Unknown,
}

/// Something that the view shows or not, whatever the game does.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HelperKind {
    /// The grid on the ground.
    Grid,
    /// A mark at each light, and how far the selected ones reach.
    Lights,
    /// A mark at each camera of the scene, and what it sees.
    Cameras,
    /// A mark at each thing that has nothing to show, such as one that only holds a place.
    Empty,
    /// The sky of the scene and its light. The game has it either way.
    Sky,
    /// Something that this version does not know.
    #[serde(other)]
    Unknown,
}

/// How the view stands.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is on or off by itself"
)]
#[non_exhaustive]
pub struct ViewState {
    /// Where the camera stands, and what it looks at.
    pub camera: CameraStand,
    /// The direction in the scene that goes to the right in the view. A camera that looks straight down says with this
    /// how it is turned.
    pub right: Position,
    /// The side from which it looks.
    pub side: ViewSide,
    /// The units of the scene from the top of the view to the bottom, at what the camera looks at.
    /// Without depth, the distance of the camera does not say this.
    pub height: Amount,
    /// Whether the scene is a flat one. Then there are no sides and no handles.
    pub is_flat: bool,
    /// What the handles do.
    pub tool: HandleTool,
    /// Which axes the handles follow.
    pub space: HandleSpace,
    /// Whether the handles move in steps.
    pub snaps: bool,
    /// How large these steps are.
    pub steps: SnapSteps,
    /// How the surfaces look.
    pub shading: Shading,
    /// Whether this graphics card can draw [`Shading::Wireframe`].
    pub has_wireframe: bool,
    /// Whether the grid shows.
    pub grid: bool,
    /// Whether the marks of the lights show.
    pub lights: bool,
    /// Whether the marks of the cameras show.
    pub cameras: bool,
    /// Whether the marks of the things that have nothing to show do.
    pub empty: bool,
    /// Whether the sky of the scene shows.
    pub sky: bool,
    /// How fast the camera flies, in units of the scene in a second.
    pub speed: Amount,
    /// Whether it looks down when the pointer goes up.
    pub up_is_down: bool,
    /// The number of the last [`ChangeView`] or [`MoveCamera`](super::MoveCamera) that the engine had before this. What
    /// comes from before the newest one is old.
    pub after: u64,
    /// The camera of the scene that the view looks through, when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<ThingNumber>,
}

impl Default for ViewState {
    /// The view right after the engine started.
    fn default() -> Self {
        Self {
            camera: CameraStand::default(),
            right: Position::default(),
            side: ViewSide::Free,
            height: Amount::default(),
            is_flat: false,
            tool: HandleTool::Select,
            space: HandleSpace::World,
            snaps: false,
            steps: SnapSteps::default(),
            shading: Shading::Lit,
            has_wireframe: true,
            grid: true,
            lights: true,
            cameras: true,
            empty: true,
            sky: true,
            speed: Amount::new(4.0).unwrap_or_default(),
            up_is_down: false,
            after: 0,
            through: None,
        }
    }
}
