// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the mouse does in the view: look around, select, and move things by their handles.
//!
//! Everything here can be asked for with a question of the link too, so the keys, the menus and an
//! agent do the same with the same code.

mod area;
mod clicked;
mod colours;
mod edges;
mod ground;
mod hand;
mod handles;
mod line_up;
mod outside;
mod preview;
mod shift;
#[cfg(test)]
pub(crate) mod table;
#[cfg(test)]
mod tests;

use bevy::app::{App, Plugin};
use bevy::ecs::resource::Resource;
use wrensmith_link::message::{HandleSpace, HandleTool, SnapSteps};

pub(crate) use clicked::place_after_click;
#[cfg(test)]
pub(crate) use colours::{darker, lighter};
pub(crate) use ground::{ground_at, places_below};
pub(crate) use hand::let_go;
pub(crate) use handles::LAYER;
pub(crate) use line_up::{Sides, places_in_line};
pub(crate) use preview::{end_drag, news, note_press};
pub(crate) use shift::{
    Aside, Group, Shift, around_without_place, inner_place, outer_place, place_at_view, places_in,
    what_differs, without_place,
};

/// It needs the part of Bevy that draws.
pub(crate) struct ToolsPlugin;

impl Plugin for ToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tools>();
        area::add_to(app);
        hand::add_to(app);
        handles::add_to(app);
        preview::add_to(app);
        colours::add_to(app);
    }
}

/// What the handles do, and how.
#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
pub(crate) struct Tools {
    pub(crate) tool: HandleTool,
    pub(crate) space: HandleSpace,
    pub(crate) snaps: bool,
    pub(crate) steps: SnapSteps,
}
