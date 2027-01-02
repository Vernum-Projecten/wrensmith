// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which cameras and lights a scene has, and with which camera its game starts.

use bevy::camera::{Camera, Camera2d, Camera3d, RenderTarget};
use bevy::ecs::change_detection::Res;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::{Or, With, Without};
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use bevy::light::{DirectionalLight, RectLight, SpotLight};
use bevy::window::WindowRef;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{
    Aims, CameraInGame, DrawsIn, Event, PathInProject, PixelSize, ThingNumber,
};
use wrensmith_scene::ThingId;

use super::unseen::named;
use crate::scene::{self, ShownScene};
use crate::show::{IsOnInGame, PartInGame};
use crate::view::ViewCamera;

/// What the app knows, and of which scene.
type Told = Option<(PathInProject, Aims)>;

/// Tells the app when something of it is new.
pub(crate) fn tell(world: &mut World, link: &Link, told: Told) -> Told {
    let scene = scene::in_view(world)?.clone();
    let Some(aims) = of(world, &scene) else {
        return told;
    };
    let now = (scene, aims);
    if told.as_ref() == Some(&now) {
        return told;
    }
    let (scene, aims) = now.clone();
    match link.tell(Event::AimsChanged { scene, aims }) {
        Ok(()) => Some(now),
        Err(_) => told,
    }
}

/// Returns what the scene in the view has now.
pub(crate) fn of(world: &mut World, scene: &PathInProject) -> Option<Aims> {
    let Found {
        mut aims,
        cameras,
        same,
    } = world.run_system_cached(find).ok()?;
    let cameras = cameras.into_iter().map(|it| {
        let mut camera = CameraInGame::new(ThingNumber(it.thing.number()));
        camera.name = named(world, scene, it.thing).name;
        (camera.is_on, camera.draws, camera.part) = (it.is_on, it.draws, it.part);
        camera.over = it.over.map(|over| named(world, scene, over));
        camera.under = it.under.map(|under| named(world, scene, under));
        camera
    });
    aims.cameras = cameras.collect();
    aims.same_order = same.map(|same| same.map(|thing| named(world, scene, thing)));
    aims.all_off = aims.all_off && scene::has_only_bevy(world);
    Some(aims)
}

type OfCamera = (
    Entity,
    &'static Camera,
    Option<&'static RenderTarget>,
    Option<&'static IsOnInGame>,
    Option<&'static PartInGame>,
);
type IsCamera = (Or<(With<Camera2d>, With<Camera3d>)>, Without<ViewCamera>);
type IsAimedLight = Or<(With<SpotLight>, With<DirectionalLight>, With<RectLight>)>;

/// What the scene has, before anybody looked up the names.
struct Found {
    aims: Aims,
    cameras: Vec<InGame>,
    /// Two with the same order.
    same: Option<[ThingId; 2]>,
}

/// What the game does with a camera.
struct InGame {
    thing: ThingId,
    is_on: bool,
    draws: DrawsIn,
    part: Option<PixelSize>,
    /// The one that it draws over.
    over: Option<ThingId>,
    /// The one that draws over it.
    under: Option<ThingId>,
}

/// A camera that draws in the window.
struct InWindow {
    order: isize,
    thing: ThingId,
    is_on: bool,
    /// Whether it draws in a part of the window only, as for two players beside each other.
    is_part: bool,
}

fn find(
    shown: Res<ShownScene>,
    cameras: Query<OfCamera, IsCamera>,
    lights: Query<Entity, IsAimedLight>,
    parents: Query<&ChildOf>,
) -> Found {
    let thing_of = |entity| shown.thing_of(entity, &parents);
    let number = |thing: ThingId| ThingNumber(thing.number());
    let mut aims = Aims::default();
    let all = lights.iter().filter(|light| shown.is_thing(*light));
    aims.lights = all.filter_map(thing_of).map(number).collect();
    aims.lights.sort_unstable();
    // The view switches every camera of the scene off.
    let is_on = |camera: &Camera, is_on: Option<&IsOnInGame>| {
        is_on.map_or(camera.is_active, |is_on| is_on.0)
    };
    let is_in_window = |target: Option<&RenderTarget>| {
        target.is_none_or(|target| matches!(target, RenderTarget::Window(WindowRef::Primary)))
    };
    let in_window = cameras
        .iter()
        .filter_map(|(entity, camera, target, on, _)| {
            let thing = thing_of(entity).filter(|_| is_in_window(target))?;
            Some(InWindow {
                order: camera.order,
                thing,
                is_part: camera.viewport.is_some(),
                is_on: is_on(camera, on),
            })
        });
    let (mut starting, off): (Vec<_>, Vec<_>) = in_window.partition(|one| one.is_on);
    aims.all_off = starting.is_empty() && !off.is_empty();
    starting.sort_by_key(|one| (one.order, one.thing));
    let mut pairs = starting.array_windows();
    let same = pairs.find(|[one, other]| one.order == other.order);
    let lowest = starting.first();
    aims.first = lowest
        .filter(|lowest| same.is_none_or(|[one, _]| one.order != lowest.order))
        .map(|lowest| number(lowest.thing));
    let same = same.filter(|same| same.iter().all(|one| !one.is_part));
    let same = same.map(|[one, other]| [one.thing, other.thing]);
    let over = |thing: ThingId| {
        let at = starting.iter().position(|one| one.thing == thing)?;
        let (below, own) = (starting.get(at.checked_sub(1)?)?, starting.get(at)?);
        let covers = below.order < own.order && !below.is_part && !own.is_part;
        covers.then_some(below.thing)
    };
    let under = |thing: ThingId| {
        let own = starting.iter().find(|one| one.thing == thing)?;
        let above = starting
            .iter()
            .find(|one| one.order > own.order && !one.is_part)?;
        Some(above.thing)
    };
    let all = cameras
        .iter()
        .filter(|(camera, ..)| shown.is_thing(*camera));
    let mut cameras: Vec<_> = all
        .filter_map(|(entity, camera, target, on, part)| {
            let thing = thing_of(entity)?;
            let draws = match &camera.viewport {
                _ if !is_in_window(target) => DrawsIn::Elsewhere,
                Some(_) => DrawsIn::PartOfWindow,
                None => DrawsIn::Window,
            };
            Some(InGame {
                thing,
                is_on: is_on(camera, on),
                draws,
                part: part.and_then(|part| part.0),
                over: over(thing),
                under: under(thing),
            })
        })
        .collect();
    cameras.sort_unstable_by_key(|camera| camera.thing);
    Found {
        aims,
        cameras,
        same,
    }
}
