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
use wrensmith_link::engine::Link;
use wrensmith_link::message::{Aims, Event, PathInProject, ThingNumber};
use wrensmith_scene::{ThingId, is_known};

use super::unseen::named;
use crate::scene::{self, ShownScene};
use crate::show::IsOnInGame;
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
    let (mut aims, same) = world.run_system_cached(find).ok()?;
    aims.same_order = same.map(|same| same.map(|thing| named(world, scene, thing)));
    // This runs for each picture, and looking through a large scene takes long.
    aims.all_off = aims.all_off && has_only_bevy(world, scene);
    Some(aims)
}

/// Whether no component of the game or of an add-on is in the scene, and no other scene.
fn has_only_bevy(world: &World, scene: &PathInProject) -> bool {
    let Ok(document) = scene::document_of(world, scene) else {
        return false;
    };
    let things = document.all_things().into_iter();
    let mut parts = things.filter_map(|thing| document.thing(thing));
    parts.all(|thing| thing.parts().all(|part| is_known(part.key().raw())))
}

type OfCamera = (
    Entity,
    &'static Camera,
    Option<&'static RenderTarget>,
    Option<&'static IsOnInGame>,
);
type IsCamera = (Or<(With<Camera2d>, With<Camera3d>)>, Without<ViewCamera>);
type IsAimedLight = Or<(With<SpotLight>, With<DirectionalLight>, With<RectLight>)>;

/// A camera that draws in the window.
struct InWindow {
    order: isize,
    thing: ThingId,
    is_on: bool,
}

fn find(
    shown: Res<ShownScene>,
    cameras: Query<OfCamera, IsCamera>,
    lights: Query<Entity, IsAimedLight>,
    parents: Query<&ChildOf>,
) -> (Aims, Option<[ThingId; 2]>) {
    let thing_of = |entity| shown.thing_of(entity, &parents);
    let number = |thing: ThingId| ThingNumber(thing.number());
    let themselves = |all: &mut dyn Iterator<Item = Entity>| {
        let all = all.filter(|entity| shown.is_thing(*entity));
        let mut all: Vec<_> = all.filter_map(thing_of).map(number).collect();
        all.sort_unstable();
        all
    };
    let mut aims = Aims::default();
    aims.cameras = themselves(&mut cameras.iter().map(|(entity, ..)| entity));
    aims.lights = themselves(&mut lights.iter());
    let in_window = cameras
        .iter()
        .filter_map(|(entity, camera, target, is_on)| {
            let in_window = target.is_none_or(|target| matches!(target, RenderTarget::Window(_)));
            let thing = thing_of(entity).filter(|_| in_window)?;
            Some(InWindow {
                order: camera.order,
                thing,
                // The view switches every camera of the scene off.
                is_on: is_on.map_or(camera.is_active, |is_on| is_on.0),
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
    let same = same.map(|[one, other]| [one.thing, other.thing]);
    (aims, same)
}
