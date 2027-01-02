// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Places in the world that Bevy does not work out any more.

use std::any::TypeId;

use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::ecs::component::Component;
use bevy::ecs::entity::{Entity, EntityHashMap, EntityHashSet};
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::world::{EntityRef, EntityWorldMut, World};
use bevy::transform::components::{GlobalTransform, Transform};

/// Something that stands nowhere now, because it or a thing that it is in has no place.
#[derive(Component, Debug)]
pub struct Nowhere;

/// The place in the world that the file of a thing says. Bevy keeps it while it works out no other one.
#[derive(Component, Debug)]
struct Written(GlobalTransform);

/// The place in the world that a part gives a thing without one, such as the sky of real air.
#[derive(Component, Debug)]
struct Usual(GlobalTransform);

/// Gives a thing the place that one of its parts has for it, when neither its file nor the game gave it another one.
#[cfg(feature = "bevy_light")]
pub(crate) fn stand_as_usual(thing: &mut EntityWorldMut<'_>, place: GlobalTransform) {
    let before = thing
        .get::<Usual>()
        .map_or_else(GlobalTransform::default, |usual| usual.0);
    thing.insert(Usual(place));
    if thing.contains::<Transform>() || thing.contains::<Written>() {
        return;
    }
    if thing
        .get::<GlobalTransform>()
        .is_none_or(|now| [before, GlobalTransform::default()].contains(now))
    {
        thing.insert(place);
    }
}

/// Forgets what [`stand_as_usual`] noted, and takes that place away when the thing still has it.
#[cfg(feature = "bevy_light")]
pub(crate) fn forget_usual_place(thing: &mut EntityWorldMut<'_>) {
    let usual = thing.take::<Usual>().map(|usual| usual.0);
    let own = own_place(thing.as_readonly()).unwrap_or_default();
    if !thing.contains::<Transform>()
        && let Some(mut place) = thing.get_mut::<GlobalTransform>()
        && Some(*place) == usual
    {
        *place = own;
    }
}

/// Returns the place in the world that a thing has without a `Transform`.
fn own_place(thing: EntityRef<'_>) -> Option<GlobalTransform> {
    let written = thing.get::<Written>().map(|written| written.0);
    written.or_else(|| thing.get::<Usual>().map(|usual| usual.0))
}

/// Notes the place in the world that a thing got from its file, when it just got one. Call it after each component.
pub fn note_written_place(world: &mut World, thing: Entity, kind: TypeId) {
    if kind == TypeId::of::<GlobalTransform>()
        && let Ok(mut thing) = world.get_entity_mut(thing)
        && let Some(place) = thing.get::<GlobalTransform>().copied()
    {
        thing.insert(Written(place));
        // With a `Transform` Bevy works it out, and it looks only at what changed.
        if let Some(mut place) = thing.get_mut::<Transform>() {
            place.set_changed();
        }
    }
}

/// Forgets what [`note_written_place`] noted, when that component went.
pub(crate) fn forget_written_place(world: &mut World, thing: Entity, kind: TypeId) {
    if kind == TypeId::of::<GlobalTransform>()
        && let Ok(mut thing) = world.get_entity_mut(thing)
    {
        thing.remove::<Written>();
    }
}

/// Takes the place of a thing away, which its file does not have. What the file says itself about the world stays.
pub fn remove_place(thing: &mut EntityWorldMut<'_>) {
    let own = own_place(thing.as_readonly());
    thing.remove_with_requires::<Transform>();
    if let Some(place) = own {
        thing.insert(place);
    }
}

/// Puts things where a new start has them when something that they are in has no place. `changed` are those that
/// are new, came into another thing, or got or lost a component.
///
/// Bevy works out no place for them, so they would keep the one from before. When the way to the top has places
/// again, it looks only at what changed. So they count as changed then, with everything inside them. A model or the
/// game can have put more there, and nobody noted that.
///
/// One that stood nowhere before keeps its place. Bevy worked out none for it, so the game gave it that one.
pub fn forget_old_places(world: &mut World, changed: impl Iterator<Item = Entity>) {
    note_what_stands_nowhere(world, changed, true);
    give_places_again(world);
}

/// Notes what stands nowhere before anything changes. With `is_new` it did not before, and the place from then goes.
pub(crate) fn note_what_stands_nowhere(
    world: &mut World,
    things: impl Iterator<Item = Entity>,
    is_new: bool,
) {
    let mut known: EntityHashMap<bool> = EntityHashMap::default();
    let mut lost: Vec<Entity> = Vec::new();
    for thing in things {
        let is_lost = parent_of(world, thing)
            .is_some_and(|parent| !leads_to_the_top(world, parent, &mut known));
        if is_lost || world.get::<Transform>(thing).is_none() {
            lost.push(thing);
        }
    }
    let mut seen = EntityHashSet::default();
    while let Some(thing) = lost.pop() {
        if !seen.insert(thing) {
            continue;
        }
        if let Ok(mut thing) = world.get_entity_mut(thing)
            && !thing.contains::<Nowhere>()
        {
            thing.insert(Nowhere);
            let own = own_place(thing.as_readonly());
            if is_new && let Some(mut place) = thing.get_mut::<GlobalTransform>() {
                place.set_if_neq(own.unwrap_or_default());
            }
        }
        let children = world.get::<Children>(thing).into_iter();
        lost.extend(children.flat_map(|children| children.iter().copied()));
    }
}

/// Lets Bevy work out the places of what stands somewhere again.
fn give_places_again(world: &mut World) {
    let mut known: EntityHashMap<bool> = EntityHashMap::default();
    let mut nowhere = world.query_filtered::<Entity, With<Nowhere>>();
    let mut found: Vec<Entity> = nowhere.iter(world).collect();
    found.retain(|thing| leads_to_the_top(world, *thing, &mut known));
    let mut seen = EntityHashSet::default();
    while let Some(thing) = found.pop() {
        // What is in a thing without a place waits for that one.
        if !seen.insert(thing) || !leads_to_the_top(world, thing, &mut known) {
            continue;
        }
        let mut thing = world.entity_mut(thing);
        thing.remove::<Nowhere>();
        if let Some(mut place) = thing.get_mut::<Transform>() {
            place.set_changed();
        }
        let children = thing.get::<Children>().into_iter();
        found.extend(children.flat_map(|children| children.iter().copied()));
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

#[cfg(all(test, feature = "bevy_light"))]
mod tests {
    use super::*;

    /// The sky has a usual place. When it goes, the place goes with it, and one that the game gave stays.
    #[test]
    fn a_usual_place_goes_with_the_part_that_has_it() {
        let usual = GlobalTransform::from(Transform::from_xyz(0.0, -50.0, 0.0));
        let by_game = GlobalTransform::from(Transform::from_xyz(9.0, 0.0, 0.0));
        for (given, left) in [(None, GlobalTransform::default()), (Some(by_game), by_game)] {
            let mut world = World::new();
            let mut thing = world.spawn(GlobalTransform::default());
            stand_as_usual(&mut thing, usual);
            assert_eq!(thing.get(), Some(&usual));
            if let Some(given) = given {
                thing.insert(given);
            }
            forget_usual_place(&mut thing);
            assert_eq!(thing.get(), Some(&left));
        }
    }
}
