// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which thing is in which, and in what order.

use std::collections::{BTreeMap, HashMap};

use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::ecs::component::Component;
use bevy::ecs::entity::{Entity, EntityHashMap, EntityHashSet};
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_scene::{Document, ThingId, ThingView};

use super::ShownScene;
use super::build::is_children;

/// Up to so many things find their place one by one. For more, the whole list is made again.
const FEW: usize = 16;

/// Puts things where they stand in the document.
pub(super) fn place(
    world: &mut World,
    shown: &ShownScene,
    document: &Document,
    things: &[ThingId],
) {
    let mut by_owner: BTreeMap<ThingId, Vec<ThingId>> = BTreeMap::new();
    let mut leaving = Vec::new();
    for thing in things {
        // The order at the top means nothing to Bevy.
        let owner = document.thing(*thing).and_then(|thing| thing.owner());
        // What another list means is up to the game, and it moves nothing along by itself.
        let owner = owner.filter(|(_, list)| is_children(list.raw()));
        let owner = owner.map(|(owner, _)| owner);
        if let Some(owner) = owner {
            by_owner.entry(owner).or_default().push(*thing);
        }
        let parent = owner.and_then(|owner| shown.things.get(&owner)).copied();
        if let Some(entity) = shown.things.get(thing)
            && parent_of(world, *entity).is_some_and(|old| Some(old) != parent)
        {
            leaving.push(*entity);
        }
    }
    // All of them leave first, so no thing is ever inside itself.
    leave(world, &leaving);
    for (owner, things) in by_owner {
        let (Some(parent), Some(owner)) = (shown.things.get(&owner), document.thing(owner)) else {
            continue;
        };
        let has_children = world.get::<Children>(*parent).is_some();
        if has_children && things.len() <= FEW {
            place_few(world, shown, *parent, &owner, &things);
        } else {
            place_all(world, shown, *parent, &owner);
        }
    }
}

fn place_all(world: &mut World, shown: &ShownScene, parent: Entity, owner: &ThingView<'_>) {
    let things = children_in(owner).filter_map(|thing| shown.things.get(&thing.id()).copied());
    let mut all: Vec<Entity> = shown.children_of_base(world, owner.id()).collect();
    all.extend(things);
    if let Some(children) = world.get::<Children>(parent) {
        // A model in this thing brought these along.
        let ours: EntityHashSet = all.iter().copied().collect();
        let others = children.iter().filter(|child| !ours.contains(*child));
        all.extend(others.copied().collect::<Vec<_>>());
        world.entity_mut(parent).replace_children(&all);
    } else {
        world.entity_mut(parent).add_children(&all);
    }
}

fn place_few(
    world: &mut World,
    shown: &ShownScene,
    parent: Entity,
    owner: &ThingView<'_>,
    things: &[ThingId],
) {
    let before = |thing: ThingId| {
        let mut last = None;
        for other in children_in(owner) {
            if other.id() == thing {
                return last;
            }
            last = Some(other.id());
        }
        last
    };
    let of_base = shown.children_of_base(world, owner.id()).count();
    let mut waiting: HashMap<ThingId, Option<ThingId>> = things
        .iter()
        .map(|thing| (*thing, before(*thing)))
        .collect();
    // One comes after the thing before it has its place.
    while let Some((thing, before)) = waiting
        .iter()
        .find(|(_, before)| before.is_none_or(|before| !waiting.contains_key(&before)))
        .map(|(thing, before)| (*thing, *before))
    {
        waiting.remove(&thing);
        let Some(entity) = shown.things.get(&thing).copied() else {
            continue;
        };
        let before = before.and_then(|before| shown.things.get(&before));
        let children = world.get::<Children>(parent).into_iter();
        let mut others = children
            .flat_map(|all| all.iter())
            .filter(|child| **child != entity);
        let found = before.and_then(|before| others.position(|child| child == before));
        let place = found.map_or(of_base, |place| place.saturating_add(1));
        world.entity_mut(parent).insert_children(place, &[entity]);
    }
}

/// Returns the things that stand in this one, in their order.
fn children_in<'d>(owner: &ThingView<'d>) -> impl Iterator<Item = ThingView<'d>> {
    let lists = owner.lists();
    let lists = lists.filter(|list| is_children(list.relationship().raw()));
    lists.flat_map(|list| list.things())
}

fn parent_of(world: &World, thing: Entity) -> Option<Entity> {
    world.get::<ChildOf>(thing).map(ChildOf::parent)
}

/// Takes things out of what they are in.
fn leave(world: &mut World, things: &[Entity]) {
    let mut by_parent: BTreeMap<Entity, EntityHashSet> = BTreeMap::new();
    for thing in things {
        if let Some(parent) = parent_of(world, *thing) {
            by_parent.entry(parent).or_default().insert(*thing);
        }
    }
    for (parent, leaving) in by_parent {
        if leaving.len() <= FEW {
            for thing in leaving {
                world.entity_mut(thing).remove::<ChildOf>();
            }
            continue;
        }
        // Bevy looks through the whole list for each one that goes.
        let children = world.get::<Children>(parent).into_iter();
        let stay = children.flat_map(|all| all.iter()).copied();
        let stay: Vec<Entity> = stay.filter(|child| !leaving.contains(child)).collect();
        world.entity_mut(parent).replace_children(&stay);
    }
}

/// Removes things with everything in them.
pub(super) fn remove(world: &mut World, shown: &mut ShownScene, things: &[ThingId]) {
    let gone = things.iter().filter_map(|thing| shown.things.remove(thing));
    let gone: Vec<Entity> = gone.collect();
    let all: EntityHashSet = gone.iter().copied().collect();
    for thing in &gone {
        shown.entities.remove(thing);
    }
    for thing in things {
        shown.remove_base(world, *thing);
    }
    let is_outer = |thing: &Entity| {
        let parent = parent_of(world, *thing);
        parent.is_none_or(|parent| !all.contains(&parent))
    };
    let outer: Vec<Entity> = gone.iter().copied().filter(is_outer).collect();
    leave(world, &outer);
    for thing in outer.into_iter().chain(gone) {
        // Those inside another one went with it.
        if let Ok(thing) = world.get_entity_mut(thing) {
            thing.despawn();
        }
    }
}

/// Something that stands nowhere now, because a thing that it is in has no place.
#[derive(Component)]
pub(super) struct Nowhere;

/// Puts things where the game has them when something that they are in has no place.
///
/// Bevy then works out no place for them. In a game they never had one, and here they still have the one
/// from before.
pub(super) fn forget_old_places<'t>(
    world: &mut World,
    shown: &ShownScene,
    changed: impl Iterator<Item = &'t ThingId>,
) {
    let mut known: EntityHashMap<bool> = EntityHashMap::default();
    let mut lost: Vec<Entity> = Vec::new();
    for thing in changed.filter_map(|thing| shown.things.get(thing)) {
        let is_lost = parent_of(world, *thing)
            .is_some_and(|parent| !leads_to_the_top(world, parent, &mut known));
        if is_lost {
            lost.push(*thing);
        } else if world.get::<Transform>(*thing).is_none() {
            let children = world.get::<Children>(*thing).into_iter();
            lost.extend(children.flat_map(|children| children.iter().copied()));
        }
    }
    while let Some(thing) = lost.pop() {
        if let Some(mut place) = world.get_mut::<GlobalTransform>(thing)
            && *place != GlobalTransform::default()
        {
            *place = GlobalTransform::default();
            world.entity_mut(thing).insert(Nowhere);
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
