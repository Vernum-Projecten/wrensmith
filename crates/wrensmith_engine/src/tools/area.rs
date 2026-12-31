// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The box that the pointer draws around things.

use bevy::app::{App, PostUpdate};
use bevy::camera::Camera;
use bevy::color::{Alpha as _, Color};
use bevy::ecs::change_detection::Res;
use bevy::ecs::query::With;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::Query;
use bevy::gizmos::AppGizmoBuilder as _;
use bevy::gizmos::config::{GizmoConfig, GizmoConfigGroup};
use bevy::gizmos::gizmos::Gizmos;
use bevy::math::Vec2;
use bevy::reflect::Reflect;
use bevy::transform::TransformSystems;
use bevy::transform::components::GlobalTransform;

use super::hand::Hand;
use crate::view::ViewCamera;

#[derive(Debug, Default, GizmoConfigGroup, Reflect)]
struct AreaLines;

pub(super) fn add_to(app: &mut App) {
    let lines = GizmoConfig {
        depth_bias: -1.0,
        ..GizmoConfig::default()
    };
    app.insert_gizmo_config(AreaLines, lines)
        .add_systems(PostUpdate, draw.after(TransformSystems::Propagate));
}

fn draw(
    hand: Res<Hand>,
    views: Query<(&Camera, &GlobalTransform), With<ViewCamera>>,
    mut lines: Gizmos<AreaLines>,
) {
    let Hand::Around(from, to) = *hand else {
        return;
    };
    let Ok((view, eye)) = views.single() else {
        return;
    };
    // The dark box around the bright one shows on every background.
    let least = from.min(to);
    let most = from.max(to);
    let dark = Color::BLACK.with_alpha(0.6);
    let mut around = |more: f32, color: Color| {
        let (least, most) = (least - more, most + more);
        let corners = [
            least,
            Vec2::new(most.x, least.y),
            most,
            Vec2::new(least.x, most.y),
            least,
        ];
        let on_glass = corners.iter().filter_map(|corner| {
            let ray = view.viewport_to_world(eye, *corner).ok()?;
            // A little behind the nearest plane, or the lines would be cut off.
            let ahead = ray.direction.dot(*eye.forward()).max(0.1);
            let near = view.ndc_to_world(eye, bevy::math::Vec3::ZERO.with_z(0.99))?;
            let distance = (near - eye.translation()).dot(*eye.forward()).max(0.001);
            let begun = (ray.origin - eye.translation()).dot(*eye.forward());
            Some(ray.get_point((distance - begun).max(0.0) / ahead))
        });
        lines.linestrip(on_glass.collect::<Vec<_>>(), color);
    };
    around(1.0, dark);
    around(0.0, Color::WHITE);
}
