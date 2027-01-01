// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Things of the scene that a system of a game removed from the world.
//!
//! The scene still has them. One comes back, with what it is in and what is in it, as soon as somebody edits it or
//! drags it.

use std::borrow::Cow;
use std::collections::HashSet;

use bevy::ecs::world::World;
use wrensmith_scene::{Changes, Document, ThingId};

use super::ShownScene;

impl ShownScene {
    /// Whether a thing of the scene is in the world no more.
    pub(super) fn is_lost(&self, world: &World, thing: ThingId) -> bool {
        let entity = self.things.get(&thing);
        entity.is_some_and(|entity| world.get_entity(*entity).is_err())
    }
}

/// Adds the lost things to some changes that are about them.
pub(super) fn with_lost<'c>(
    world: &World,
    shown: &mut ShownScene,
    document: &Document,
    changes: &'c Changes,
) -> Cow<'c, Changes> {
    let edited = changes.parts.iter().map(|part| part.thing);
    let touched = changes.added.iter().chain(&changes.moved).copied();
    let mut seen = HashSet::new();
    let mut lost = Vec::new();
    for thing in touched.chain(edited) {
        let mut next = Some(thing);
        while let Some(thing) = next.filter(|thing| seen.insert(*thing)) {
            if shown.is_lost(world, thing) {
                lost.push(thing);
            }
            let view = document.thing(thing);
            next = view.and_then(|view| Some(view.owner()?.0));
        }
    }
    if lost.is_empty() {
        return Cow::Borrowed(changes);
    }
    let mut changes = changes.clone();
    let mut back = HashSet::new();
    while let Some(thing) = lost.pop() {
        if !back.insert(thing) {
            continue;
        }
        if let Some(entity) = shown.things.get(&thing) {
            shown.entities.remove(entity);
        }
        changes.added.push(thing);
        let lists = document.thing(thing).into_iter();
        let inside = lists.flat_map(|thing| thing.lists().collect::<Vec<_>>());
        let inside =
            inside.flat_map(|list| list.things().map(|thing| thing.id()).collect::<Vec<_>>());
        // Bevy removed most of them with the thing that they are in. The others were elsewhere, and go back into it.
        let (with_it, elsewhere) = inside.partition(|thing| shown.is_lost(world, *thing));
        lost.extend::<Vec<_>>(with_it);
        changes.moved.extend::<Vec<_>>(elsewhere);
    }
    Cow::Owned(changes)
}
