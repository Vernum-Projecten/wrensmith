// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Places in the world that Bevy does not work out any more.

use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::ecs::component::Component;
use bevy::ecs::entity::{Entity, EntityHashMap, EntityHashSet};
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::transform::components::{GlobalTransform, Transform};

/// Something that stands nowhere now, because a thing that it is in has no place.
#[derive(Component, Debug)]
pub struct Nowhere;

/// Puts things where a new start has them when something that they are in has no place. `changed` are those that
/// are new, came into another thing, or got or lost a component.
///
/// Bevy works out no place for them, so they would keep the one from before. When the way to the top has places
/// again, it looks only at what changed, so they count as changed then.
pub fn forget_old_places(world: &mut World, changed: impl Iterator<Item = Entity>) {
    let mut known: EntityHashMap<bool> = EntityHashMap::default();
    let mut lost: Vec<Entity> = Vec::new();
    for thing in changed {
        let is_lost = parent_of(world, thing)
            .is_some_and(|parent| !leads_to_the_top(world, parent, &mut known));
        if is_lost {
            lost.push(thing);
        } else if world.get::<Transform>(thing).is_none() {
            let children = world.get::<Children>(thing).into_iter();
            lost.extend(children.flat_map(|children| children.iter().copied()));
        }
    }
    let mut seen = EntityHashSet::default();
    while let Some(thing) = lost.pop() {
        if !seen.insert(thing) {
            continue;
        }
        if let Some(mut place) = world.get_mut::<GlobalTransform>(thing) {
            place.set_if_neq(GlobalTransform::default());
            if world.get::<Nowhere>(thing).is_none() {
                world.entity_mut(thing).insert(Nowhere);
            }
        }
        let children = world.get::<Children>(thing).into_iter();
        lost.extend(children.flat_map(|children| children.iter().copied()));
    }
    let mut nowhere = world.query_filtered::<Entity, With<Nowhere>>();
    let nowhere: Vec<Entity> = nowhere.iter(world).collect();
    for thing in nowhere {
        if leads_to_the_top(world, thing, &mut known) {
            let mut thing = world.entity_mut(thing);
            thing.remove::<Nowhere>();
            // Bevy works out only the places of what changed.
            if let Some(mut place) = thing.get_mut::<Transform>() {
                place.set_changed();
            }
        }
    }
}

/// Whether a thing and all that it is in have a place.
fn leads_to_the_top(world: &World, from: Entity, known: &mut EntityHashMap<bool>) -> bool {
    let mut way = Vec::new();
    let mut thing = from;
    let leads = loop {
        if let Some(leads) = known.get(&thing) {
            break *leads;
        }
        way.push(thing);
        if world.get::<Transform>(thing).is_none() {
            break false;
        }
        match parent_of(world, thing) {
            Some(parent) => thing = parent,
            None => break true,
        }
    };
    known.extend(way.into_iter().map(|thing| (thing, leads)));
    leads
}

fn parent_of(world: &World, thing: Entity) -> Option<Entity> {
    world.get::<ChildOf>(thing).map(ChildOf::parent)
}
