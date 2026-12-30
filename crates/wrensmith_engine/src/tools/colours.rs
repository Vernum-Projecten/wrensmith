// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the handles look.
//!
//! Bevy gives them its material for things in the light, and with its switch `unlit` the graphics
//! card still gets the whole arithmetic. On Windows the first handle took 8 seconds. The meshes
//! and their places stay Bevy's.

use bevy::app::{App, PostStartup, PostUpdate};
use bevy::asset::Assets;
use bevy::camera::visibility::{Visibility, VisibilitySystems};
use bevy::color::{Color, Mix as _, Srgba};
use bevy::ecs::change_detection::{DetectChangesMut as _, Res, ResMut};
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query};
use bevy::gizmos::transform_gizmo::{
    COLOR_VIEW, INACTIVE_ALPHA, TransformGizmoAxis, TransformGizmoMeshMarker,
    TransformGizmoSettings, TransformGizmoState,
};
use bevy::mesh::MeshTag;
use bevy::pbr::{MeshMaterial3d, StandardMaterial};

use super::handles::AfterHandles;
use crate::show::{AXES, Plain, tag};

/// How far the handle below the pointer goes to white. Bevy only makes it a little stronger, and then
/// a red one looks like the darker green one to people without the cones for red.
const TO_WHITE: f32 = 0.5;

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

/// Shows the handles of the tool, each in the colour of its direction.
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
        let colour = colour_of(handle.axis);
        look.set_if_neq(tag(match lit {
            Some(axis) if axis == handle.axis => lighter(colour),
            _ if state.active => darker(colour),
            _ => colour,
        }));
    }
}

const fn colour_of(axis: TransformGizmoAxis) -> Color {
    let [x, y, z] = AXES;
    match axis {
        TransformGizmoAxis::X => x,
        TransformGizmoAxis::Y => y,
        TransformGizmoAxis::Z => z,
        TransformGizmoAxis::View => COLOR_VIEW,
    }
}

/// The colour of the handle below the pointer.
pub(crate) fn lighter(colour: Color) -> Color {
    colour.to_srgba().mix(&Srgba::WHITE, TO_WHITE).into()
}

/// The colour of the others during a drag, as Bevy makes it.
pub(crate) fn darker(colour: Color) -> Color {
    let colour = colour.to_srgba();
    Srgba::rgb(
        colour.red * INACTIVE_ALPHA,
        colour.green * INACTIVE_ALPHA,
        colour.blue * INACTIVE_ALPHA,
    )
    .into()
}
