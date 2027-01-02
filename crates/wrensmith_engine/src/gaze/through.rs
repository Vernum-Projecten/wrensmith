// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looking through a camera of the scene, which then goes along with the view.
//!
//! The camera moves in the picture only. The app hears each place where it comes to rest, also the last one before the
//! view leaves it, and makes an edit of it. Whatever else changes the camera in the scene, such as an undo, takes the
//! view along.

use std::collections::VecDeque;

use bevy::app::{App, PostUpdate};
use bevy::camera::{Camera2d, Camera3d, CameraUpdateSystems, OrthographicProjection, Projection};
use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::world::World;
use bevy::math::Vec3;
use bevy::reflect::PartialReflect as _;
use bevy::transform::TransformSystems;
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_link::engine::Link;
use wrensmith_link::message::Event;
#[cfg(test)]
use wrensmith_link::message::ThingAt;
use wrensmith_scene::ThingId;

use super::kept::{Place, place_now};
use super::look::{BACK, EyeItem};
use super::{Eye, FIRST_DISTANCE, Journey, moves};
use crate::pace::Redraw;
use crate::scene::{self, ShownScene};
use crate::select;
use crate::tools;
use crate::view::{self, Kind, Stand, ViewCamera};

/// The camera of the scene that the view looks through.
#[derive(Debug, Default, Resource)]
pub(crate) struct Through {
    now: Option<Held>,
    /// What the app does not know yet.
    news: VecDeque<Event>,
}

#[derive(Debug)]
struct Held {
    thing: ThingId,
    kind: Kind,
    /// Where a person looked before.
    before: Option<Place>,
    /// Where the scene has the camera.
    by_scene: Transform,
    /// The places that the app heard. Each one comes back as a change of the scene.
    told: Vec<Told>,
}

/// A place of the camera, in the world and in what it is in.
#[derive(Clone, Copy, Debug)]
struct Told {
    outer: Transform,
    inner: Transform,
}

impl Through {
    /// Returns the camera.
    pub(crate) fn thing(&self) -> Option<ThingId> {
        self.now.as_ref().map(|held| held.thing)
    }

    /// Takes what the app would hear.
    #[cfg(test)]
    pub(crate) fn news(&mut self) -> Vec<ThingAt> {
        let all = self.news.drain(..);
        let camera = |event| match event {
            Event::CameraMoved { camera, .. } => Some(camera),
            _ => None,
        };
        all.filter_map(camera).collect()
    }
}

pub(super) fn add_to(app: &mut App) {
    app.add_systems(
        PostUpdate,
        follow
            .before(CameraUpdateSystems)
            .before(TransformSystems::Propagate),
    );
}

/// Looks through a camera of the scene in the view. Returns whether the thing is one.
pub(crate) fn look_through(world: &mut World, thing: ThingId) -> bool {
    let Some((entity, kind)) = camera_of(world, thing) else {
        return false;
    };
    let (Some(place), Some(lens)) = (stand_of(world, thing), world.get::<Projection>(entity))
    else {
        return false;
    };
    let lens = lens.clone();
    leave(world);
    tools::let_go(world);
    let before = place_now(world);
    view::look(world, Stand { kind, place, lens });
    world.resource_mut::<Through>().now = Some(Held {
        thing,
        kind,
        before,
        by_scene: place,
        told: Vec::new(),
    });
    world.resource_mut::<Redraw>().ask();
    true
}

/// Goes back to where the view looked before. Returns whether it looked through a camera.
pub(crate) fn leave(world: &mut World) -> bool {
    let Some(mut held) = world.resource_mut::<Through>().now.take() else {
        return false;
    };
    tools::let_go(world);
    if stand_together(world, &mut held) {
        tell_place(world, &mut held);
    }
    end(world, held);
    true
}

fn end(world: &mut World, held: Held) {
    world.resource_mut::<Journey>().stop();
    // The edit puts it there again when there is one.
    let shown = world.resource::<ShownScene>();
    let entity = shown.entity_of(held.thing);
    if let (Some(entity), Some(place)) = (entity, shown.place_of(held.thing))
        && let Some(mut now) = world.get_mut::<Transform>(entity)
    {
        now.set_if_neq(place);
    }
    match held.before {
        Some(before) => before.bring_back(world),
        None => view::look(world, Stand::default()),
    }
    world.resource_mut::<Redraw>().ask();
}

/// Tells the app where the camera came to rest. What it does not take now, it hears later.
pub(crate) fn tell_camera(world: &mut World, link: &Link) {
    let mut through = world.resource_mut::<Through>();
    let through = through.bypass_change_detection();
    while let Some(event) = through.news.front().cloned() {
        if link.tell(event).is_err() {
            return;
        }
        through.news.pop_front();
    }
}

/// Whether the view looks through a camera without depth. Nothing gets larger when that one comes nearer.
pub(crate) fn has_no_nearer(world: &mut World) -> bool {
    if world.resource::<Through>().now.is_none() {
        return false;
    }
    let mut lenses = world.query_filtered::<&Projection, With<ViewCamera>>();
    matches!(lenses.single(world), Ok(Projection::Orthographic(_)))
}

fn camera_of(world: &World, thing: ThingId) -> Option<(Entity, Kind)> {
    let entity = world.resource::<ShownScene>().entity_of(thing)?;
    let camera = world.get_entity(entity).ok()?;
    if camera.contains::<Camera3d>() {
        Some((entity, Kind::Deep))
    } else {
        camera
            .contains::<Camera2d>()
            .then_some((entity, Kind::Flat))
    }
}

/// Returns where the scene has a camera. What is around it can be turned over or flat, so its directions say how it
/// looks.
fn stand_of(world: &World, thing: ThingId) -> Option<Transform> {
    let global: GlobalTransform = tools::outer_place(world, thing);
    let place = Transform::from_translation(global.translation());
    let place = place.looking_to(global.forward(), global.up());
    place.is_finite().then_some(place)
}

fn eye_now(world: &mut World) -> Option<Transform> {
    let mut eyes = world.query_filtered::<&Transform, With<ViewCamera>>();
    eyes.single(world).ok().copied()
}

/// Whether nobody sees a difference between two places.
fn is_same(one: &Transform, other: &Transform) -> bool {
    let size = one.translation.abs().max_element().max(1.0);
    one.translation.abs_diff_eq(other.translation, size * 1e-4)
        && one.rotation.angle_between(other.rotation) < 1e-3
}

/// Lets the camera and the view stand in the same place.
fn follow(world: &mut World) {
    let mut through = world.resource_mut::<Through>();
    let Some(mut held) = through.bypass_change_detection().now.take() else {
        return;
    };
    if !stand_together(world, &mut held) {
        // The camera is gone, and the view with it.
        tools::let_go(world);
        end(world, held);
        return;
    }
    if !moves(world) {
        tell_place(world, &mut held);
    }
    let mut through = world.resource_mut::<Through>();
    through.bypass_change_detection().now = Some(held);
}

/// Takes the camera along with the view, or the view with the camera. Returns whether there still is one.
fn stand_together(world: &mut World, held: &mut Held) -> bool {
    let now = camera_of(world, held.thing).filter(|(_, kind)| *kind == held.kind);
    let (Some((camera, _)), Some(by_scene)) = (now, stand_of(world, held.thing)) else {
        return false;
    };
    let mut goes_along = select::is_locked(world, held.thing);
    if held.by_scene != by_scene {
        held.by_scene = by_scene;
        let mut told = held.told.iter();
        if let Some(ours) = told.position(|told| is_same(&told.outer, &by_scene)) {
            // The edits before it came together with it.
            held.told.drain(..=ours);
        } else {
            held.told.clear();
            world.resource_mut::<Journey>().stop();
            goes_along = true;
        }
    }
    let lens = world.get::<Projection>(camera).cloned();
    let mut eyes = world.query_filtered::<Eye, With<ViewCamera>>();
    let (Ok(mut eye), Some(lens)) = (eyes.single_mut(world), lens) else {
        return true;
    };
    keep_lens(&mut eye, lens, held.kind);
    if goes_along {
        eye.place.set_if_neq(by_scene);
    }
    let place = *eye.place;
    let inner = (!is_same(&place, &by_scene))
        .then(|| tools::inner_place(world, held.thing, place))
        .flatten();
    let inner = inner.or_else(|| world.resource::<ShownScene>().place_of(held.thing));
    if let (Some(inner), Some(mut own)) = (inner, world.get_mut::<Transform>(camera)) {
        own.set_if_neq(inner);
    }
    true
}

/// Notes for the app where the camera rests, when it does not know that.
fn tell_place(world: &mut World, held: &mut Held) {
    let Some(outer) = eye_now(world) else { return };
    let last = held.told.last().map_or(held.by_scene, |told| told.outer);
    if is_same(&outer, &last) {
        return;
    }
    let scene = scene::in_view(world).cloned();
    let inner = tools::inner_place(world, held.thing, outer);
    let (Some(scene), Some(inner)) = (scene, inner) else {
        return;
    };
    // Edits that are still on their way can have changed more than the scene says here.
    let others = held.told.iter().map(|told| told.inner);
    let camera = tools::what_differs(world, held.thing, inner, others);
    let without_transform = tools::around_without_place(world, held.thing);
    held.told.push(Told { outer, inner });
    let mut through = world.resource_mut::<Through>();
    through
        .bypass_change_detection()
        .news
        .push_back(Event::CameraMoved {
            scene,
            camera,
            without_transform,
        });
}

/// Gives the view the lens of the camera back, because nearer means nearer here and not another lens.
fn keep_lens(eye: &mut EyeItem<'_, '_>, lens: Projection, kind: Kind) {
    if kind == Kind::Deep
        && !matches!(lens, Projection::Perspective(_))
        && eye.distance().to_bits() == BACK.to_bits()
    {
        // Every move of a view without depth goes far back, so that nothing is behind it.
        let first = FIRST_DISTANCE;
        let forward: Vec3 = *eye.place.forward();
        eye.place.translation += forward * (BACK - first);
        eye.control.last_anchor_depth = -f64::from(first);
    }
    if !is_same_lens(&eye.lens, &lens) {
        *eye.lens = lens.clone();
    }
    if !is_same_lens(&eye.gaze.free, &lens) {
        eye.gaze.free = lens;
    }
}

/// Compares what a person can set. Bevy works out the rest from the size of the view.
fn is_same_lens(one: &Projection, other: &Projection) -> bool {
    let of_flat = |lens: &OrthographicProjection| {
        (
            [lens.near, lens.far, lens.scale].map(f32::to_bits),
            lens.viewport_origin,
        )
    };
    match (one, other) {
        (Projection::Perspective(one), Projection::Perspective(other)) => {
            let of = |lens: &bevy::camera::PerspectiveProjection| {
                (
                    [lens.fov, lens.near, lens.far].map(f32::to_bits),
                    lens.near_clip_plane,
                )
            };
            of(one) == of(other)
        }
        (Projection::Orthographic(one), Projection::Orthographic(other)) => {
            let has_same_mode = one.scaling_mode.reflect_partial_eq(&other.scaling_mode);
            of_flat(one) == of_flat(other) && has_same_mode == Some(true)
        }
        // Nothing here can tell two lenses of a game apart, and the view began with the right one.
        (Projection::Custom(_), Projection::Custom(_)) => true,
        _ => false,
    }
}
