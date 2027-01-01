// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where things stand by the scene alone. In the world, a drag or a system of a game can have moved them.

use std::collections::HashSet;

use bevy::ecs::change_detection::{DetectChangesMut as _, Mut};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::transform::components::Transform;
use wrensmith_link::message::PathInProject;
use wrensmith_loader::host::remove_place;
use wrensmith_scene::{Changes, Document, ThingId};

use super::{ShownScene, follow, place};

impl ShownScene {
    /// Returns the place that a thing has in what it is in. One without a written place has the one that it got when
    /// it was made.
    pub(crate) fn place_of(&self, thing: ThingId) -> Option<Transform> {
        self.places.get(&thing).copied()
    }

    /// Returns the thing that moves this one along.
    pub(crate) fn parent_of(&self, thing: ThingId) -> Option<ThingId> {
        self.parents.get(&thing).copied()
    }

    /// Notes the place of a thing that was made and has none in the scene.
    pub(super) fn note_place(&mut self, world: &World, thing: ThingId) {
        let entity = self.things.get(&thing);
        if let Some(place) = entity.and_then(|entity| world.get::<Transform>(*entity)) {
            self.places.entry(thing).or_insert(*place);
        }
    }

    /// Whether a thing and what it is in are in the world, and the thing is somewhere else.
    pub(super) fn is_elsewhere(&self, world: &World, thing: ThingId) -> bool {
        let Some(entity) = self
            .entity_of(thing)
            .filter(|thing| world.get_entity(*thing).is_ok())
        else {
            return false;
        };
        let now = world.get::<ChildOf>(entity).map(ChildOf::parent);
        now != self
            .parent_of(thing)
            .and_then(|parent| self.entity_of(parent))
    }
}

/// Puts things and what they are in back where the scene has them. Nothing else of them is made again, unless one is
/// in the world no more.
pub(in crate::scene) fn stand_again(
    world: &mut World,
    path: &PathInProject,
    document: &Document,
    things: &[ThingId],
) {
    let shown = world.resource::<ShownScene>();
    let mut seen = HashSet::with_capacity(things.len());
    let mut all = Vec::with_capacity(things.len());
    for thing in things {
        let mut next = Some(*thing);
        while let Some(thing) = next.filter(|thing| seen.insert(*thing)) {
            all.push(thing);
            next = shown.parent_of(thing);
        }
    }
    let lost = all.iter().copied();
    let lost: Vec<ThingId> = lost.filter(|thing| shown.is_lost(world, *thing)).collect();
    if !lost.is_empty() {
        let changes = Changes {
            moved: lost,
            ..Changes::default()
        };
        follow(world, path, document, &changes);
    }
    world.resource_scope(|world, mut shown: Mut<ShownScene>| {
        let elsewhere = all.iter().copied();
        let elsewhere = elsewhere.filter(|thing| shown.is_elsewhere(world, *thing));
        let elsewhere: Vec<ThingId> = elsewhere.collect();
        if !elsewhere.is_empty() {
            place::place(world, &mut shown, document, &elsewhere);
        }
        for thing in all {
            let entity = shown.entity_of(thing);
            let Some(Ok(mut entity)) = entity.map(|entity| world.get_entity_mut(entity)) else {
                continue;
            };
            match (shown.place_of(thing), entity.get_mut::<Transform>()) {
                (Some(place), Some(mut now)) => {
                    now.set_if_neq(place);
                }
                (Some(place), None) => {
                    entity.insert(place);
                }
                (None, Some(_)) => {
                    remove_place(&mut entity);
                }
                (None, None) => {}
            }
        }
    });
}
