// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A drag of a handle that goes on when the pointer leaves the view.
//!
//! Bevy 0.20.1 asks its window where the pointer is, and a window knows no place outside itself. So
//! the drag would stand still there. This does the same with a place from the app, with the
//! arithmetic that Bevy makes public.

use bevy::camera::Camera;
use bevy::ecs::change_detection::{DetectChangesMut as _, Res};
use bevy::ecs::query::With;
use bevy::ecs::system::{Query, Single};
use bevy::gizmos::transform_gizmo::{
    TransformGizmoAxis, TransformGizmoCamera, TransformGizmoMode, TransformGizmoSettings,
    TransformGizmoState, axis_direction, effective_space, gizmo_rotation, intersect_plane,
    translation_plane_normal,
};
use bevy::math::{Quat, Vec2, Vec3, ops};
use bevy::transform::components::{GlobalTransform, Transform};
use bevy::window::{PrimaryWindow, Window};

use super::hand::Hand;
use super::handles::Pivot;

/// The smallest scale that a handle gives, as in Bevy.
const LEAST_SCALE: f32 = 0.01;

/// Moves the handles while the pointer is outside.
pub(super) fn go_on_outside(
    hand: Res<Hand>,
    state: Res<TransformGizmoState>,
    settings: Res<TransformGizmoSettings>,
    window: Single<&Window, With<PrimaryWindow>>,
    views: Query<(&Camera, &GlobalTransform), With<TransformGizmoCamera>>,
    mut pivots: Query<&mut Transform, With<Pivot>>,
) {
    let Hand::Handles(at) = *hand else { return };
    if !state.active || window.cursor_position().is_some() {
        return;
    }
    if let (Ok((camera, eye)), Ok(mut pivot)) = (views.single(), pivots.single_mut())
        && let Some(new) = dragged(&state, &settings, (camera, eye), at)
    {
        pivot.set_if_neq(new);
    }
}

fn snapped(value: f32, step: Option<f32>) -> f32 {
    step.map_or(value, |step| (value / step).round() * step)
}

fn snapped_place(place: Vec3, step: Option<f32>) -> Vec3 {
    Vec3::from(place.to_array().map(|value| snapped(value, step)))
}

/// Returns where the handles belong when the pointer is at a place, in units of the interface.
pub(super) fn dragged(
    state: &TransformGizmoState,
    settings: &TransformGizmoSettings,
    (camera, eye): (&Camera, &GlobalTransform),
    at: Vec2,
) -> Option<Transform> {
    let axis = state.axis?;
    let is_grey = axis == TransformGizmoAxis::View;
    let (middle, begun) = (state.gizmo_origin, state.drag_start_world);
    let mut new = state.start_transform;
    let turn = gizmo_rotation(&GlobalTransform::from(new), effective_space(settings));
    let along = axis_direction(axis, turn, eye).normalize();
    let ray = camera.viewport_to_world(eye, at).ok()?;
    let level = if is_grey || settings.mode == TransformGizmoMode::Rotate {
        along
    } else {
        translation_plane_normal(ray, along)
    };
    let hit = intersect_plane(ray, level, middle)?;
    match settings.mode {
        TransformGizmoMode::Translate if is_grey => {
            let place = new.translation + hit - begun;
            new.translation = snapped_place(place, settings.snap_translate);
        }
        TransformGizmoMode::Translate => {
            let by = (hit - begun).dot(along);
            new.translation += along * snapped(by, settings.snap_translate);
        }
        TransformGizmoMode::Rotate => {
            let now = (hit - middle).normalize();
            let angle = ops::atan2(along.dot(begun.cross(now)), begun.dot(now));
            let angle = snapped(angle, settings.snap_rotate);
            new.rotation = Quat::from_axis_angle(along, angle) * new.rotation;
        }
        TransformGizmoMode::Scale => {
            let arm = begun - middle;
            let direction = if is_grey { arm.try_normalize()? } else { along };
            let (before, now) = (arm.dot(direction), (hit - middle).dot(direction));
            let factor = if is_grey {
                ops::exp((now - before) * settings.scale_sensitivity)
            } else if before.abs() > f32::EPSILON {
                1.0 + (now / before - 1.0) * settings.scale_sensitivity
            } else {
                1.0
            };
            let step = settings.snap_scale;
            let least = step.unwrap_or(LEAST_SCALE);
            let scaled = |scale: f32| snapped((scale * factor).max(LEAST_SCALE), step).max(least);
            match axis {
                TransformGizmoAxis::X => new.scale.x = scaled(new.scale.x),
                TransformGizmoAxis::Y => new.scale.y = scaled(new.scale.y),
                TransformGizmoAxis::Z => new.scale.z = scaled(new.scale.z),
                TransformGizmoAxis::View => {
                    new.scale = Vec3::from(new.scale.to_array().map(scaled));
                }
            }
        }
    }
    new.is_finite().then_some(new)
}
