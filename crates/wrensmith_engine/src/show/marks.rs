// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Marks for what has no body: lights, cameras, and anything else without one that is selected.
//!
//! Bevy draws the lines, and how far a selected light reaches. It can also draw what a camera
//! sees, up to its farthest place. That is a kilometre as a rule and fills the view, so the lines
//! here end near the camera.

use bevy::app::{App, PostUpdate};
use bevy::camera::{Camera, Projection};
use bevy::color::{Alpha as _, Color};
use bevy::ecs::change_detection::{DetectChanges as _, Res, ResMut};
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query, SystemParam};
use bevy::gizmos::AppGizmoBuilder as _;
use bevy::gizmos::config::{GizmoConfig, GizmoConfigGroup, GizmoLineConfig};
use bevy::gizmos::gizmos::Gizmos;
use bevy::light::gizmos::{LightGizmoColor, LightGizmoConfigGroup, ShowLightGizmo};
use bevy::math::{Isometry3d, Vec3};
use bevy::reflect::Reflect;
use bevy::transform::TransformSystems;
use bevy::transform::components::GlobalTransform;

use super::Shown;
use crate::pace::Redraw;
use crate::scene::{Scenes, ShownScene};
use crate::select::{Bodies, COLOUR, Mark, Marks, Selected};
use crate::view::ViewCamera;

/// How large a mark is from its middle, in units of the interface.
const SIZE: f32 = 7.0;

/// How far the lines of a camera go, in units of the scene.
const REACH: f32 = 1.5;

/// The lines of the marks, over everything else.
#[derive(Debug, Default, GizmoConfigGroup, Reflect)]
struct MarkLines;

/// The dark lines below them, so that they show on every background.
#[derive(Debug, Default, GizmoConfigGroup, Reflect)]
struct MarkEdges;

pub(super) fn add_to(app: &mut App) {
    // The later group wins only where it is nearer, and Bevy does not say which one it draws first.
    // So the edges are a little farther away, and still in front of the whole scene.
    let lines = |width, depth_bias| GizmoConfig {
        depth_bias,
        line: GizmoLineConfig {
            width,
            ..GizmoLineConfig::default()
        },
        ..GizmoConfig::default()
    };
    app.insert_gizmo_config(MarkEdges, lines(4.0, -0.99))
        .insert_gizmo_config(MarkLines, lines(1.75, -1.0))
        .insert_gizmo_config(LightGizmoConfigGroup::default(), lines(1.5, -1.0))
        .add_systems(
            PostUpdate,
            (show_reach, ask, draw)
                .chain()
                .after(TransformSystems::Propagate),
        );
}

fn ask(shown: Res<Shown>, selected: Res<Selected>, mut redraw: ResMut<Redraw>) {
    if shown.is_changed() || selected.is_changed() {
        redraw.ask();
    }
}

/// Shows how far the selected lights reach.
fn show_reach(
    selected: Res<Selected>,
    scenes: Res<Scenes>,
    scene: Res<ShownScene>,
    shown: Res<Shown>,
    marks: Marks,
    reaching: Query<Entity, With<ShowLightGizmo>>,
    mut commands: Commands,
) {
    if !(selected.is_changed() || scenes.is_changed() || shown.is_changed()) {
        return;
    }
    let things = scenes.shown().map_or(&[][..], |path| selected.of(path));
    let things = things.iter().filter_map(|thing| scene.entity_of(*thing));
    let wanted: Vec<Entity> = things.filter(|thing| marks.is_light(*thing)).collect();
    for entity in reaching.iter().filter(|entity| !wanted.contains(entity)) {
        commands.entity(entity).remove::<ShowLightGizmo>();
    }
    for entity in wanted {
        if !reaching.contains(entity) {
            let color = Some(LightGizmoColor::Manual(COLOUR.with_alpha(0.7)));
            commands.entity(entity).insert(ShowLightGizmo { color });
        }
    }
}

type Seen = (&'static Camera, &'static GlobalTransform);

/// Draws in both widths at once.
#[derive(SystemParam)]
struct Pen<'w, 's> {
    lines: Gizmos<'w, 's, MarkLines>,
    edges: Gizmos<'w, 's, MarkEdges>,
}

impl Pen<'_, '_> {
    fn strip(&mut self, points: &[Vec3], color: Color) {
        self.lines.linestrip(points.iter().copied(), color);
        let dark = Color::BLACK.with_alpha(0.6);
        self.edges.linestrip(points.iter().copied(), dark);
    }

    fn circle(&mut self, middle: Isometry3d, radius: f32, color: Color) {
        self.lines.circle(middle, radius, color).resolution(16);
        let dark = Color::BLACK.with_alpha(0.6);
        self.edges.circle(middle, radius, dark).resolution(16);
    }
}

fn draw(
    selected: Res<Selected>,
    scenes: Res<Scenes>,
    scene: Res<ShownScene>,
    marks: Marks,
    bodies: Bodies,
    lenses: Query<&Projection>,
    views: Query<Seen, With<ViewCamera>>,
    mut pen: Pen,
) {
    let Ok((view, eye)) = views.single() else {
        return;
    };
    let things = scenes.shown().map_or(&[][..], |path| selected.of(path));
    let things = things.iter().filter_map(|thing| scene.entity_of(*thing));
    let things: std::collections::HashSet<Entity> = things.collect();
    for (entity, place, mark) in marks.iter() {
        let Some(unit) = unit_at(view, eye, place.translation()) else {
            continue;
        };
        let color = if things.contains(&entity) {
            COLOUR
        } else {
            Color::WHITE
        };
        match mark {
            Mark::Light => light(&mut pen, place.translation(), eye, unit * SIZE, color),
            Mark::Camera => {
                let middle = Isometry3d::new(place.translation(), eye.rotation());
                pen.circle(middle, unit * SIZE * 0.5, color);
                if let Ok(lens) = lenses.get(entity) {
                    sight(&mut pen, place, lens, color);
                }
            }
        }
    }
    // Only a cross shows where something without a body is.
    let mut bare: Vec<Entity> = things.into_iter().collect();
    bare.retain(|thing| !marks.contains(*thing) && bodies.parts(*thing).next().is_none());
    for thing in bare {
        if let Some(place) = bodies.place(thing)
            && let Some(unit) = unit_at(view, eye, place)
        {
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                let along = axis * unit * SIZE * 1.5;
                pen.strip(&[place - along, place + along], COLOUR);
            }
        }
    }
}

/// Returns how long one unit of the interface is at a place in the scene.
pub(crate) fn unit_at(view: &Camera, eye: &GlobalTransform, place: Vec3) -> Option<f32> {
    let here = view.world_to_viewport(eye, place).ok()?;
    let distance = eye.translation().distance(place).max(1e-6);
    let step = distance * 0.01;
    let there = view
        .world_to_viewport(eye, place + eye.right() * step)
        .ok()?;
    let unit = step / here.distance(there);
    unit.is_finite().then_some(unit)
}

/// A circle with rays, which faces the eye.
fn light(pen: &mut Pen<'_, '_>, place: Vec3, eye: &GlobalTransform, size: f32, color: Color) {
    let turn = eye.rotation();
    pen.circle(Isometry3d::new(place, turn), size * 0.5, color);
    for ray in 0..8_u8 {
        let angle = f32::from(ray) * std::f32::consts::FRAC_PI_4;
        let (up, right) = angle.sin_cos();
        let along = turn * Vec3::new(right, up, 0.0) * size;
        pen.strip(&[place + along * 0.8, place + along * 1.3], color);
    }
}

/// What a camera sees.
fn sight(pen: &mut Pen<'_, '_>, place: &GlobalTransform, lens: &Projection, color: Color) {
    let (near, far) = (0.0, REACH.min(lens.far()));
    let corners = lens.get_frustum_corners(-near, -far);
    let [a, b, c, d, e, f, g, h] = corners.map(|corner| place.transform_point(corner.into()));
    if corners.iter().any(|corner| !corner.is_finite()) {
        return;
    }
    pen.strip(&[a, b, c, d, a], color);
    pen.strip(&[e, f, g, h, e], color);
    for (near, far) in [(a, e), (b, f), (c, g), (d, h)] {
        pen.strip(&[near, far], color);
    }
}
