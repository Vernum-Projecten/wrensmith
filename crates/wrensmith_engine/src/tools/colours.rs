// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the handles look.
//!
//! Bevy gives them its material for things in the light, and with its switch `unlit` the graphics
//! card still gets the whole arithmetic. On Windows the first handle took 13 seconds. The meshes,
//! their places and their colours stay Bevy's.

use bevy::app::{App, PostStartup, PostUpdate};
use bevy::asset::Assets;
use bevy::camera::visibility::{Visibility, VisibilitySystems};
use bevy::color::{Color, Srgba};
use bevy::ecs::change_detection::{DetectChangesMut as _, Res, ResMut};
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query};
use bevy::gizmos::transform_gizmo::{
    COLOR_VIEW, COLOR_X, COLOR_Y, COLOR_Z, INACTIVE_ALPHA, TransformGizmoAxis,
    TransformGizmoMeshMarker, TransformGizmoSettings, TransformGizmoState,
};
use bevy::mesh::MeshTag;
use bevy::pbr::{MeshMaterial3d, StandardMaterial};

use super::handles::AfterHandles;
use crate::show::{Plain, tag};

/// How much lighter Bevy makes the handle below the pointer.
const LIGHTER: f32 = 1.4;

pub(super) fn add_to(app: &mut App) {
    app.add_systems(PostStartup, dress).add_systems(
        PostUpdate,
        paint
            .after(AfterHandles)
            .before(VisibilitySystems::VisibilityPropagate),
    );
}

type Dressed = (
    With<TransformGizmoMeshMarker>,
    With<MeshMaterial3d<StandardMaterial>>,
);

/// Without its own material Bevy leaves the look of a handle alone, and `paint` does the rest.
fn dress(
    handles: Query<Entity, Dressed>,
    mut plains: ResMut<Assets<Plain>>,
    mut commands: Commands,
) {
    let plain = MeshMaterial3d(plains.add(Plain::like(None)));
    for handle in &handles {
        commands
            .entity(handle)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((plain.clone(), MeshTag::default()));
    }
}

/// Shows the handles of the tool, each in the colour that Bevy gives it.
fn paint(
    settings: Res<TransformGizmoSettings>,
    state: Res<TransformGizmoState>,
    mut handles: Query<(&TransformGizmoMeshMarker, &mut Visibility, &mut MeshTag)>,
) {
    let lit = if state.active {
        state.axis
    } else {
        state.hovered_axis
    };
    for (handle, mut visibility, mut look) in &mut handles {
        visibility.set_if_neq(if handle.mode == settings.mode {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let by = match lit {
            Some(axis) if axis == handle.axis => LIGHTER,
            _ if state.active => INACTIVE_ALPHA,
            _ => 1.0,
        };
        look.set_if_neq(tag(colour_of(handle.axis, by)));
    }
}

fn colour_of(axis: TransformGizmoAxis, by: f32) -> Color {
    let colour = match axis {
        TransformGizmoAxis::X => COLOR_X,
        TransformGizmoAxis::Y => COLOR_Y,
        TransformGizmoAxis::Z => COLOR_Z,
        TransformGizmoAxis::View => COLOR_VIEW,
    };
    let Srgba {
        red, green, blue, ..
    } = colour.to_srgba();
    let [red, green, blue] = [red, green, blue].map(|part| (part * by).min(1.0));
    Color::srgb(red, green, blue)
}
