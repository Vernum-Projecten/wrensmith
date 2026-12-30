// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Brings the spawned scenes along when their file changed.
//!
//! Bevy reads the file again and leaves the entities as they are. Here only what is different in
//! the file is made again. So the game keeps its own components, its own children, and every value
//! that the file did not touch.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use bevy::asset::{AssetEvent, Assets};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::message::MessageReader;
use bevy::ecs::name::Name;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::system::{Commands, Query, Res};
use bevy::ecs::world::World;
use bevy::reflect::TypeRegistry;
use bevy::scene::{ResolvedScene, ScenePatch};
use tracing::info;

use crate::build::{FileThing, FromFile, insert, mark, point, spawn};
use crate::flat::{Flat, FlatThing};
use crate::relation::Relation;

/// Looks which files Bevy read again.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy gives a system its values so"
)]
pub(crate) fn follow_files(
    mut events: MessageReader<'_, '_, AssetEvent<ScenePatch>>,
    patches: Res<'_, Assets<ScenePatch>>,
    things: Query<'_, '_, (Entity, &FileThing)>,
    mut commands: Commands<'_, '_>,
) {
    for event in events.read() {
        let AssetEvent::LoadedWithDependencies { id } = event else {
            continue;
        };
        let patch = patches.get(*id);
        let resolved = patch.and_then(|patch| patch.resolved.as_ref());
        let Some(new) = resolved.and_then(|resolved| flat_of(&resolved.scene)) else {
            continue;
        };
        let mut scenes: HashMap<(Entity, usize), Old> = HashMap::new();
        for (entity, thing) in things {
            if thing.flat.path != new.path || Arc::ptr_eq(&thing.flat, new) {
                continue;
            }
            let key = (thing.first, Arc::as_ptr(&thing.flat).addr());
            let old = scenes.entry(key).or_insert_with(|| Old {
                flat: Arc::clone(&thing.flat),
                entities: vec![None; thing.flat.things.len()],
            });
            if let Some(place) = old.entities.get_mut(thing.at) {
                *place = Some(entity);
            }
        }
        if !scenes.is_empty() {
            info!("{} changed, and shows in {} places", new.path, scenes.len());
        }
        for old in scenes.into_values() {
            let new = Arc::clone(new);
            commands.queue(move |world: &mut World| old.become_like(world, &new));
        }
    }
}

pub(crate) fn flat_of(scene: &ResolvedScene) -> Option<&Arc<Flat>> {
    let template = scene.get_direct_erased_template(std::any::TypeId::of::<FromFile>())?;
    let template: &dyn std::any::Any = template;
    Some(&template.downcast_ref::<FromFile>()?.flat)
}

/// A spawned scene, as its file was.
struct Old {
    flat: Arc<Flat>,
    /// The entity of each thing. The game may have removed some.
    entities: Vec<Option<Entity>>,
}

impl Old {
    fn become_like(self, world: &mut World, new: &Arc<Flat>) {
        let Some(first) = self.entities.first().copied().flatten() else {
            return;
        };
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let same = pairs(&self.flat, new);
        let stays: HashSet<usize> = same.iter().flatten().copied().collect();
        for (at, entity) in self.entities.iter().enumerate() {
            if let Some(entity) = *entity
                && !stays.contains(&at)
                && let Ok(entity) = world.get_entity_mut(entity)
            {
                entity.despawn();
            }
        }
        let mut entities: Vec<Option<Entity>> = vec![None; new.things.len()];
        for (at, thing) in new.things.iter().enumerate() {
            let old = same.get(at).copied().flatten();
            let Some(old) = old else {
                let owner = thing.owner.and_then(|(owner, _)| *entities.get(owner)?);
                // What the game removed takes its things along.
                if owner.is_some() {
                    spawn(
                        world,
                        &registry,
                        new,
                        at..at.saturating_add(1),
                        &mut entities,
                    );
                }
                continue;
            };
            let entity = self.entities.get(old).copied().flatten();
            let entity = entity.filter(|entity| world.get_entity(*entity).is_ok());
            if let Some(place) = entities.get_mut(at) {
                *place = entity;
            }
            if let (Some(entity), Some(old)) = (entity, self.flat.things.get(old)) {
                change(world, &registry, entity, old, thing);
            }
        }
        point(world, &registry, new, 0..new.things.len(), &entities);
        sort_children(world, new, &entities);
        if let Some(place) = entities.first_mut() {
            *place = Some(first);
        }
        mark(world, new, &entities);
    }
}

/// Finds for each new thing the old one that it was. A name decides, and then the place.
fn pairs(old: &Flat, new: &Flat) -> Vec<Option<usize>> {
    type Key<'f> = (usize, Relation, Option<&'f str>, usize);
    let mut seen: HashMap<(usize, Relation, Option<&str>), usize> = HashMap::new();
    let mut known: HashMap<Key<'_>, usize> = HashMap::new();
    for (at, thing) in old.things.iter().enumerate() {
        if let Some((owner, relation)) = thing.owner {
            let name = thing.name.as_deref();
            let times = seen.entry((owner, relation, name)).or_default();
            known.insert((owner, relation, name, *times), at);
            *times = times.saturating_add(1);
        }
    }
    let mut same: Vec<Option<usize>> = vec![Some(0)];
    seen.clear();
    for thing in new.things.iter().skip(1) {
        // An owner stands before what is in it, so it has its pair already.
        let found = thing.owner.and_then(|(owner, relation)| {
            let (owner, name) = (same.get(owner).copied().flatten()?, thing.name.as_deref());
            let times = seen.entry((owner, relation, name)).or_default();
            let key = (owner, relation, name, *times);
            *times = times.saturating_add(1);
            known.get(&key).copied()
        });
        same.push(found);
    }
    same
}

/// Changes the components of a thing that are different in the file now.
fn change(
    world: &mut World,
    registry: &TypeRegistry,
    entity: Entity,
    old: &FlatThing,
    new: &FlatThing,
) {
    if old.name != new.name
        && let Ok(mut entity) = world.get_entity_mut(entity)
        // The game can have given it another one.
        && entity.get::<Name>().map(Name::as_str) == old.name.as_deref()
    {
        match &new.name {
            Some(name) => entity.insert(Name::new(name.to_string())),
            None => entity.remove::<Name>(),
        };
    }
    let is_there = |thing: &FlatThing, kind| thing.components.iter().any(|it| it.kind == kind);
    let gone = old.components.iter().map(|component| component.kind);
    let gone: Vec<_> = gone.filter(|kind| !is_there(new, *kind)).collect();
    for kind in &gone {
        if let Some(kind) = registry.get_type_data::<ReflectComponent>(*kind)
            && let Ok(mut entity) = world.get_entity_mut(entity)
        {
            kind.remove(&mut entity);
        }
    }
    for component in &new.components {
        let known = old.components.iter().find(|it| it.kind == component.kind);
        let is_same = known.is_some_and(|known| known.is_same(component));
        // Another component can need the one that is gone, and gets a default for it only when it
        // comes itself.
        if !is_same || !gone.is_empty() {
            insert(world, registry, entity, component);
        }
    }
}

/// Puts the children in the order of the file, before those that the game added.
fn sort_children(world: &mut World, flat: &Flat, entities: &[Option<Entity>]) {
    let mut lists: BTreeMap<Entity, Vec<Entity>> = BTreeMap::new();
    for (at, thing) in flat.things.iter().enumerate() {
        if let Some((owner, Relation::Child)) = thing.owner
            && let Some(owner) = entities.get(owner).copied().flatten()
            && let Some(entity) = entities.get(at).copied().flatten()
            && world
                .get::<ChildOf>(entity)
                .is_some_and(|of| of.parent() == owner)
        {
            lists.entry(owner).or_default().push(entity);
        }
    }
    for (owner, mut list) in lists {
        let there: Vec<Entity> = world
            .get::<Children>(owner)
            .map(|children| children.iter().copied().collect())
            .unwrap_or_default();
        let ours: HashSet<Entity> = list.iter().copied().collect();
        list.extend(there.iter().copied().filter(|child| !ours.contains(child)));
        if list != there
            && let Ok(mut owner) = world.get_entity_mut(owner)
        {
            owner.replace_children(&list);
        }
    }
}
