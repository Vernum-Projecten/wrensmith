// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Brings the spawned scenes along when their file changed.
//!
//! Bevy reads the file again and leaves the entities as they are. Here only what is different in the file
//! is made again, and there the file wins, also over what the game did in the meantime. Everything else
//! stays as the game has it, and what Rust code put over the file stays for good.

use std::any::TypeId;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use bevy::asset::{AssetEvent, AssetId, AssetPath, AssetServer, Assets, Handle};
use bevy::ecs::change_detection::Mut;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::MessageReader;
use bevy::ecs::name::Name;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::ecs::world::World;
use bevy::reflect::TypeRegistry;
use bevy::scene::{ResolvedScene, ScenePatch};
use bevy::world_serialization::{
    DynamicWorldRoot, WorldAssetRoot, WorldInstance, WorldInstanceSpawner,
};
use tracing::info;

use crate::build::{FileThing, FromFile, insert, mark, point, set_all, spawn};
use crate::flat::{Flat, FlatComponent, FlatThing, FlatValue};
use crate::place::{forget_old_places, forget_written_place, note_what_stands_nowhere};
use crate::relation::{Relation, know_relationships};
use crate::required::{Again, Given, follow_what_is_brought, keep_what_the_game_did, of_code};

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
        if new.is_blank {
            // Many programs empty a file before they write it, and Bevy can read it in between.
            info!("{} is empty now, and what it showed stays", new.path);
            continue;
        }
        let mut waits_for = None;
        let mut scenes: HashMap<(Entity, usize), Old> = HashMap::new();
        for (entity, thing) in things {
            if thing.flat.path != new.path || Arc::ptr_eq(&thing.flat, new) {
                continue;
            }
            let was_whole = |path: &&AssetPath<'static>| !thing.flat.unfinished.contains(path);
            if let Some(inside) = new.unfinished.iter().find(was_whole) {
                // Its things would go and come back new, without what the game did to them.
                waits_for = Some(inside);
                continue;
            }
            let key = (thing.first, Arc::as_ptr(&thing.flat).addr());
            let old = scenes.entry(key).or_insert_with(|| Old {
                flat: Arc::clone(&thing.flat),
                entities: vec![None; thing.flat.things.len()],
                by_code: Vec::new(),
            });
            if thing.at == 0 {
                old.by_code.clone_from(&thing.by_code);
            }
            if let Some(place) = old.entities.get_mut(thing.at) {
                *place = Some(entity);
            }
        }
        if let Some(inside) = waits_for {
            info!("{} stays as it is until {inside} is right", new.path);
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
    let template = scene.get_direct_erased_template(TypeId::of::<FromFile>())?;
    let template: &dyn std::any::Any = template;
    Some(&template.downcast_ref::<FromFile>()?.flat)
}

/// A spawned scene, as its file was.
struct Old {
    flat: Arc<Flat>,
    /// The entity of each thing. The game may have removed some.
    entities: Vec<Option<Entity>>,
    by_code: Vec<Given>,
}

impl Old {
    fn become_like(self, world: &mut World, new: &Arc<Flat>) {
        let Some(first) = self.entities.first().copied().flatten() else {
            return;
        };
        let mut by_code = self.by_code;
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        know_relationships(world, &registry);
        let same = pairs(&self.flat, new);
        // What stands nowhere is noted, for when the things around it get a place.
        note_what_stands_nowhere(world, self.entities.iter().copied().flatten(), false);
        let stays: HashSet<usize> = same.iter().flatten().copied().collect();
        for (at, entity) in self.entities.iter().enumerate() {
            if let Some(entity) = *entity
                && !stays.contains(&at)
                && let Ok(entity) = world.get_entity_mut(entity)
            {
                entity.despawn();
            }
        }
        let code_wins = match (self.flat.things.first(), new.things.first()) {
            (Some(old), Some(new)) => {
                let kinds = kinds_changed(old, new).into_iter();
                let kinds = kinds.chain([TypeId::of::<Name>()]);
                of_code(world, &registry, first, kinds, &mut by_code)
            }
            _ => HashSet::new(),
        };
        let nothing = HashSet::new();
        let (mut moved, mut brought_again) = (Vec::new(), Vec::new());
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
                        &[],
                    );
                }
                moved.extend(entities.get(at).copied().flatten());
                continue;
            };
            let entity = self.entities.get(old).copied().flatten();
            let entity = entity.filter(|entity| world.get_entity(*entity).is_ok());
            if let Some(place) = entities.get_mut(at) {
                *place = entity;
            }
            if let (Some(entity), Some(old)) = (entity, self.flat.things.get(old)) {
                let stays = if at == 0 { &code_wins } else { &nothing };
                let (went, again) = change(world, &registry, entity, (old, thing), stays);
                moved.extend(went.then_some(entity));
                brought_again.push((entity, again));
            }
        }
        // What points to the same things as before stays, with what the game changed in it.
        let mut stays: HashSet<(usize, TypeId)> = code_wins.iter().map(|kind| (0, *kind)).collect();
        for (at, thing) in new.things.iter().enumerate() {
            let Some(old_at) = same.get(at).copied().flatten() else {
                continue;
            };
            let old = self.flat.things.get(old_at).into_iter();
            let old: Vec<&FlatComponent> = old.flat_map(|old| &old.components).collect();
            for component in &thing.components {
                let known = old.iter().find(|old| old.kind == component.kind);
                if let FlatValue::Points = component.value
                    && let Some(known) = known
                    && known.is_same(component)
                    && self.flat.targets(known, &self.entities) == new.targets(component, &entities)
                {
                    stays.insert((at, component.kind));
                }
            }
        }
        let is_wanted = |at, kind| !stays.contains(&(at, kind));
        let things = 0..new.things.len();
        point(world, &registry, new, things, &entities, is_wanted);
        for (entity, again) in brought_again {
            keep_what_the_game_did(world, &registry, entity, again);
        }
        sort_lists(world, &registry, new, &entities);
        forget_old_places(world, moved.into_iter());
        if let Some(place) = entities.first_mut() {
            *place = Some(first);
        }
        mark(world, new, &entities, &by_code);
        set_all(world, new, &entities);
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

/// Returns the components that a file says something else about than before.
fn kinds_changed(old: &FlatThing, new: &FlatThing) -> HashSet<TypeId> {
    let is_same = |one: &FlatComponent, all: &[FlatComponent]| {
        let known = all.iter().find(|it| it.kind == one.kind);
        known.is_some_and(|known| known.is_same(one))
    };
    let gone = old.components.iter();
    let gone = gone.filter(|it| !is_same(it, &new.components));
    let come = new.components.iter();
    let come = come.filter(|it| !is_same(it, &old.components));
    gone.chain(come).map(|it| it.kind).collect()
}

/// Changes the components of a thing that are different in the file now, apart from those that stay.
/// Returns whether any went, and those that something else brings now.
fn change(
    world: &mut World,
    registry: &TypeRegistry,
    entity: Entity,
    (old, new): (&FlatThing, &FlatThing),
    stays: &HashSet<TypeId>,
) -> (bool, Vec<Again>) {
    if old.name != new.name
        && !stays.contains(&TypeId::of::<Name>())
        && let Ok(mut entity) = world.get_entity_mut(entity)
    {
        match &new.name {
            Some(name) => entity.insert(Name::new(name.to_string())),
            None => entity.remove::<Name>(),
        };
    }
    let changed = kinds_changed(old, new);
    let is_there = |kind| new.components.iter().any(|it| it.kind == kind);
    let gone = changed.iter().copied();
    let gone = gone.filter(|kind| !is_there(*kind) && !stays.contains(kind));
    let gone: Vec<TypeId> = gone.collect();
    if gone.contains(&TypeId::of::<WorldAssetRoot>())
        || gone.contains(&TypeId::of::<DynamicWorldRoot>())
    {
        remove_model(world, entity);
    }
    for kind in &gone {
        if let Some(kind) = registry.get_type_data::<ReflectComponent>(*kind)
            && let Ok(mut entity) = world.get_entity_mut(entity)
        {
            kind.remove(&mut entity);
        }
    }
    for kind in &gone {
        forget_written_place(world, entity, *kind);
    }
    let is_fixed = |kind| stays.contains(&kind) || is_there(kind);
    let is_changed = |kind| changed.contains(&kind);
    let things = (old, new);
    let again =
        follow_what_is_brought(world, registry, entity, things, &gone, is_fixed, is_changed);
    for component in &new.components {
        if changed.contains(&component.kind) && !stays.contains(&component.kind) {
            insert(world, registry, entity, component);
        }
    }
    (!gone.is_empty() || !again.is_empty(), again)
}

/// Removes the things of a model. Bevy only forgets them when the component with the model goes, so this comes first.
/// `WorldInstance` stays, because Bevy finds with it what to forget.
fn remove_model(world: &mut World, entity: Entity) {
    let Some(model) = world.get::<WorldInstance>(entity).map(|model| **model) else {
        return;
    };
    if world.contains_resource::<WorldInstanceSpawner>() {
        world.resource_scope(|world, mut models: Mut<'_, WorldInstanceSpawner>| {
            models.despawn_instance_sync(world, &model);
        });
    }
}

/// Puts what is in a thing in the order of the file, before what the game added.
fn sort_lists(
    world: &mut World,
    registry: &TypeRegistry,
    flat: &Flat,
    entities: &[Option<Entity>],
) {
    let mut lists: BTreeMap<(Entity, Relation), Vec<Entity>> = BTreeMap::new();
    for (at, thing) in flat.things.iter().enumerate() {
        if let Some((owner, relation)) = thing.owner
            && let Some(owner) = entities.get(owner).copied().flatten()
            && let Some(entity) = entities.get(at).copied().flatten()
        {
            lists.entry((owner, relation)).or_default().push(entity);
        }
    }
    for ((owner, relation), mut list) in lists {
        let Some(there) = relation.listed(world, registry, owner) else {
            continue;
        };
        // The game can have moved some to another place.
        let theirs: HashSet<Entity> = there.iter().copied().collect();
        list.retain(|thing| theirs.contains(thing));
        let ours: HashSet<Entity> = list.iter().copied().collect();
        list.extend(there.iter().copied().filter(|thing| !ours.contains(thing)));
        if list != there {
            relation.sort(world, registry, owner, &list);
        }
    }
}

/// The scenes that others need and that are not there, each with those that need it.
#[derive(Default, Resource)]
pub(crate) struct Missing(HashMap<AssetId<ScenePatch>, Awaited>);

struct Awaited {
    /// Bevy tells about a new file only while somebody asks for it.
    _file: Handle<ScenePatch>,
    needed_by: HashSet<AssetPath<'static>>,
}

/// Loads a scene again when one in it comes that was missing. Bevy notes only the files that it could
/// read.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy gives a system its values so"
)]
pub(crate) fn await_missing(
    mut events: MessageReader<'_, '_, AssetEvent<ScenePatch>>,
    patches: Res<'_, Assets<ScenePatch>>,
    server: Res<'_, AssetServer>,
    mut missing: ResMut<'_, Missing>,
) {
    if !server.watching_for_changes() {
        return;
    }
    for event in events.read() {
        let AssetEvent::LoadedWithDependencies { id } = event else {
            continue;
        };
        for path in missing.0.remove(id).into_iter().flat_map(|it| it.needed_by) {
            server.reload(path);
        }
        let patch = patches.get(*id);
        let resolved = patch.and_then(|patch| patch.resolved.as_ref());
        let Some(flat) = resolved.and_then(|resolved| flat_of(&resolved.scene)) else {
            continue;
        };
        for path in &flat.missing {
            let file: Handle<ScenePatch> = server.load(path.clone());
            let awaited = missing.0.entry(file.id()).or_insert_with(|| Awaited {
                _file: file,
                needed_by: HashSet::new(),
            });
            awaited.needed_by.insert(flat.path.clone());
        }
    }
}
