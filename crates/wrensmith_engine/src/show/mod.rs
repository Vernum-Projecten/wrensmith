// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the view shows a scene: with light or without, with the edges of the triangles, and with
//! what helps to edit it. None of it is in the scene.

mod grid;
mod marks;
mod plain;
mod sample;
mod shading;
mod sky;
#[cfg(test)]
mod tests;

use bevy::app::{App, Plugin};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::resource::Resource;
use wrensmith_link::message::Shading;

pub(crate) use grid::GridLook;
pub(crate) use marks::unit_at;
pub(crate) use plain::{Plain, tag};
pub(crate) use sample::{Samples, let_the_scene_go_first};
pub(crate) use sky::{
    IsOnInGame, PartInGame, SkyInGame, SkyLightInGame, of_a_camera as sky_of_a_camera,
};

/// The colours of the directions X, Y and Z, for the handles and the grid. The design has the same, and
/// everybody can tell them apart.
pub(crate) const AXES: [Color; 3] = [
    Color::srgb_u8(0xdf, 0x2a, 0x2a),
    Color::srgb_u8(0x4a, 0xde, 0x80),
    Color::srgb_u8(0x30, 0x72, 0xf0),
];

/// The layer of the grid and of the marks. Only the camera of the view sees it, beside the scene.
pub(crate) const LAYER: usize = 29;

/// It needs the part of Bevy that draws.
pub(crate) struct ShowPlugin;

impl Plugin for ShowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shown>();
        grid::add_to(app);
        marks::add_to(app);
        plain::add_to(app);
        sample::add_to(app);
        shading::add_to(app);
        sky::add_to(app);
    }
}

/// What the view shows, and how.
#[derive(Clone, Copy, Debug, PartialEq, Resource)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is on or off by itself"
)]
pub(crate) struct Shown {
    pub(crate) shading: Shading,
    pub(crate) grid: bool,
    pub(crate) lights: bool,
    pub(crate) cameras: bool,
    /// The marks of what has nothing to show.
    pub(crate) empty: bool,
    /// The sky of the scene.
    pub(crate) sky: bool,
    /// Whether the graphics card can draw the edges of triangles.
    pub(crate) has_wireframe: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            shading: Shading::Lit,
            grid: true,
            lights: true,
            cameras: true,
            empty: true,
            sky: true,
            has_wireframe: false,
        }
    }
}

/// Something in the world that Bevy or this engine places again in each round, from others that
/// are watched. It asks for no picture by itself, see `pace/redraw.rs`.
#[derive(Component, Debug)]
pub(crate) struct Helper;
