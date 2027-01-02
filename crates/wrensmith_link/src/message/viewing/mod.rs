// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app and the engine say about looking at a scene, and about what is selected in it.
//!
//! The mouse in the view does most of this too, and it arrives as an [`Input`](super::Input). These
//! messages are for the keys, the menus and an agent. Nothing here changes a scene, apart from
//! [`MoveThings`].

mod aims;
mod camera;
mod handles;
mod number;
mod options;
mod select;
mod unseen;

pub use aims::{Aims, CameraInGame, DrawsIn};
pub use camera::{CameraMove, CameraPlace, CameraStand, MoveCamera, ViewSide};
pub use handles::{HandleSpace, HandleTool, LineUp, MoveThings, SnapSteps, ThingMove};
pub use number::{Amount, Position};
pub use options::{ChangeView, HelperKind, ReadView, Shading, ViewChange, ViewState};
pub use select::{
    EndPick, HideAndLock, PickThing, Picked, ReadSelection, Select, SelectHow, SelectWhat,
    Selection,
};
pub use unseen::{NamedThing, WhyUnseen};
