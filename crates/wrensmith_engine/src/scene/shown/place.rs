// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which thing is in which, and in what order.

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::ecs::entity::{Entity, EntityHashSet};
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::world::World;
use wrensmith_scene::{Document, ThingId, ThingView};

use super::ShownScene;
use super::build::is_children;

/// Up to so many things find their place one by one. For more, the whole list is made again.
const FEW: usize = 16;

/// Puts things where they stand in the document, and what they are in too when a system of a game moved that.
pub(super) fn place(
    world: &mut World,
    shown: &mut ShownScene,
    document: &Document,
    things: &[ThingId],
) {
    for thing in things {
        // The order at the top means nothing to Bevy.
        let owner = document.thing(*thing).and_then(|thing| thing.owner());
        // What another list means is up to the game, and it moves nothing along by itself.
        let owner = owner.filter(|(_, list)| is_children(list.raw()));
        if let Some((owner, _)) = owner {
            shown.parents.insert(*thing, owner);
        } else {
            shown.parents.remove(thing);
        }
    }
    let mut by_owner: BTreeMap<ThingId, Vec<ThingId>> = BTreeMap::new();
    let mut leaving = Vec::new();
    for thing in shown.with_moved_owners(world, things) {
        let owner = shown.parent_of(thing);
        if let Some(owner) = owner {
            by_owner.entry(owner).or_default().push(thing);
        }
        let parent = owner.and_then(|owner| shown.things.get(&owner)).copied();
        if let Some(entity) = shown.things.get(&thing)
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
        // A system of a game can have removed it.
        if world.get_entity(*parent).is_err() {
            continue;
        }
        let has_children = world.get::<Children>(*parent).is_some();
        if has_children && things.len() <= FEW {
            place_few(world, shown, *parent, &owner, &things);
        } else {
            place_all(world, shown, *parent, &owner);
        }
    }
}

impl ShownScene {
    /// Adds what some things are in, as far as it is somewhere else in the world. It could be in one of the things
    /// there, and then they would be in themselves.
    fn with_moved_owners(&self, world: &World, things: &[ThingId]) -> Vec<ThingId> {
        let mut seen: HashSet<ThingId> = things.iter().copied().collect();
        let mut all = things.to_vec();
        for thing in things {
            let mut next = self.parent_of(*thing);
            while let Some(owner) = next.filter(|owner| seen.insert(*owner)) {
                if self.is_elsewhere(world, owner) {
                    all.push(owner);
                }
                next = self.parent_of(owner);
            }
        }
        all
    }
}

fn place_all(world: &mut World, shown: &ShownScene, parent: Entity, owner: &ThingView<'_>) {
    let things = children_in(owner).filter_map(|thing| shown.things.get(&thing.id()).copied());
    let things = things.filter(|thing| world.get_entity(*thing).is_ok());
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
    // A system of a game can have removed some of them, or put them elsewhere.
    let is_here = |thing: &ThingId| {
        let entity = shown.things.get(thing);
        let now = entity.and_then(|entity| parent_of(world, *entity));
        now == Some(parent) || things.contains(thing)
    };
    let before = |thing: ThingId| {
        let mut last = None;
        for other in children_in(owner) {
            if other.id() == thing {
                return last;
            }
            last = Some(other.id()).filter(is_here).or(last);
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
pub(super) fn remove(
    world: &mut World,
    shown: &mut ShownScene,
    document: &Document,
    things: &[ThingId],
) {
    let gone = things.iter().filter_map(|thing| shown.things.remove(thing));
    let gone: Vec<Entity> = gone.collect();
    let all: EntityHashSet = gone.iter().copied().collect();
    for thing in &gone {
        shown.entities.remove(thing);
    }
    for thing in things {
        shown.places.remove(thing);
        shown.parents.remove(thing);
        shown.remove_base(world, *thing);
    }
    let others = others_in(world, shown, &gone, &all);
    let entities = others.iter().filter_map(|thing| shown.things.get(thing));
    leave(world, &entities.copied().collect::<Vec<_>>());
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
    place(world, shown, document, &others);
}

/// Finds the things that a system of a game put into some that go, and that the scene has elsewhere.
fn others_in(
    world: &World,
    shown: &ShownScene,
    gone: &[Entity],
    all: &EntityHashSet,
) -> Vec<ThingId> {
    let mut others = Vec::new();
    let mut waiting = gone.to_vec();
    while let Some(thing) = waiting.pop() {
        let children = world.get::<Children>(thing).into_iter();
        for child in children.flat_map(|all| all.iter()) {
            match shown.entities.get(child) {
                _ if all.contains(child) => {}
                Some(other) => others.push(*other),
                None => waiting.push(*child),
            }
        }
    }
    others.sort_unstable();
    others
}
