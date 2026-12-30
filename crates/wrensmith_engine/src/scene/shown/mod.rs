// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things in the world that stand for the scene in the view.
//!
//! The document is the truth, and this follows it: what is new is made, what changed is made
//! again, and everything else stays as it is.

mod build;
mod left_out;
mod names;
mod place;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use bevy::app::App;
use bevy::asset::{AssetServer, UntypedAssetId};
use bevy::ecs::entity::{Entity, EntityHashMap};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use tracing::error;
use wrensmith_bsn::{Fields, PartKind, Value, ValueKind};
use wrensmith_link::message::PathInProject;
use wrensmith_scene::{Changes, Document, PartView, ThingId};

use super::Files;
use super::files::name_of;
use super::problems::Problems;
use super::value::file_path;
use crate::view::{self, Stand};
use build::Builder;
use left_out::LeftOut;
use names::Names;

/// Lets go of models that come too late.
pub(super) fn add_to(app: &mut App) {
    app.add_observer(build::remove_late_models);
}

/// The things of the scene in the view.
#[derive(Debug, Default, Resource)]
pub(crate) struct ShownScene {
    things: HashMap<ThingId, Entity>,
    entities: EntityHashMap<ThingId>,
    names: Names,
    /// The things that have a place only because others are in them.
    lists: HashSet<ThingId>,
    /// The files that the scene uses. The watch of the files looks at them from its own thread.
    files: Arc<Mutex<HashSet<UntypedAssetId>>>,
    /// What the user heard already.
    told: LeftOut,
}

impl ShownScene {
    pub(crate) fn is_empty(&self) -> bool {
        self.things.is_empty()
    }

    /// Whether a thing belongs to the scene, also when a model in the scene brought it along.
    pub(crate) fn contains(&self, thing: Entity, parents: &Query<&ChildOf>) -> bool {
        let top = parents.iter_ancestors(thing).last().unwrap_or(thing);
        self.entities.contains_key(&top)
    }

    /// Returns the thing of the scene that something in the world belongs to, such as a part of a
    /// model.
    pub(crate) fn thing_of(&self, entity: Entity, parents: &Query<&ChildOf>) -> Option<ThingId> {
        let all = std::iter::once(entity).chain(parents.iter_ancestors(entity));
        let mut things = all.filter_map(|entity| self.entities.get(&entity));
        things.next().copied()
    }

    /// Returns what stands for a thing in the world.
    pub(crate) fn entity_of(&self, thing: ThingId) -> Option<Entity> {
        self.things.get(&thing).copied()
    }

    /// Returns everything in the world that stands for a thing.
    pub(crate) fn entities(&self) -> impl Iterator<Item = Entity> {
        self.entities.keys().copied()
    }

    /// Whether something in the world stands for a thing itself.
    pub(crate) fn is_thing(&self, entity: Entity) -> bool {
        self.entities.contains_key(&entity)
    }

    /// Whether something in the world stands for a thing with a place of its own. A list of others has
    /// one only for them.
    pub(crate) fn has_own_place(&self, entity: Entity) -> bool {
        let thing = self.entities.get(&entity);
        thing.is_some_and(|thing| !self.lists.contains(thing))
    }

    fn add_files(&self, files: HashSet<UntypedAssetId>) {
        if !files.is_empty() {
            let mut all = self.files.lock().unwrap_or_else(PoisonError::into_inner);
            all.extend(files);
        }
    }
}

/// Makes the things of a scene, and lets the view look at them.
pub(super) fn show(world: &mut World, path: &PathInProject, document: &Document) {
    let things = document.all_things();
    let loading = world.resource::<Files>().loading().clone();
    loading.show(Some(path.clone()), &files_of(document, &things, &[]));
    let shown = ShownScene::default();
    let (files, server) = (
        Arc::clone(&shown.files),
        world.resource::<AssetServer>().clone(),
    );
    loading.ask_whether_it_waits(Arc::new(move || {
        let files = files.lock().unwrap_or_else(PoisonError::into_inner);
        files.iter().any(|file| {
            server.load_state(*file).is_loading()
                || server.recursive_dependency_load_state(*file).is_loading()
        })
    }));
    world.insert_resource(shown);
    world.resource_mut::<Problems>().start_scene(path);
    let changes = Changes {
        added: things,
        ..Changes::default()
    };
    apply(world, path, document, &changes);
    match world.run_system_cached(view::first_stand) {
        Ok(stand) => view::look(world, stand),
        Err(error) => error!(%error, "the place of the view is unknown"),
    }
}

/// Lets the view follow what changed in its scene.
pub(super) fn follow(
    world: &mut World,
    path: &PathInProject,
    document: &Document,
    changes: &Changes,
) {
    let files = files_of(document, &changes.added, &changes.parts);
    world.resource::<Files>().loading().add_names(&files);
    apply(world, path, document, changes);
}

/// Tells the problems of the scene in the view once more, as they are now.
pub(super) fn tell_again(world: &mut World, path: &PathInProject, document: &Document) {
    world.resource_mut::<Problems>().start_scene(path);
    let mut shown = std::mem::take(&mut *world.resource_mut::<ShownScene>());
    shown.told = LeftOut::default();
    let left_out = {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let server = world.resource::<AssetServer>().clone();
        let mut builder = Builder::new(&registry, &server, document);
        for thing in document.all_things() {
            builder.look_at(world, &shown, thing);
        }
        builder.left_out
    };
    tell(world, path, &mut shown, left_out);
    world.insert_resource(shown);
}

/// Removes the things of the scene in the view.
pub(super) fn take(world: &mut World) {
    let loading = world.resource::<Files>().loading().clone();
    loading.show(None, &BTreeSet::new());
    let shown = std::mem::take(&mut *world.resource_mut::<ShownScene>());
    let all: Vec<Entity> = shown.entities.into_keys().collect();
    // Those inside another one go with it.
    let is_top = |world: &World, thing: Entity| world.get::<ChildOf>(thing).is_none();
    let tops: Vec<Entity> = all
        .iter()
        .copied()
        .filter(|thing| is_top(world, *thing))
        .collect();
    for thing in tops.into_iter().chain(all) {
        // Something in the scene may have removed it already.
        if let Ok(thing) = world.get_entity_mut(thing) {
            thing.despawn();
        }
    }
    view::look(world, Stand::default());
}

/// Does what [`Changes`] says, in its order.
fn apply(world: &mut World, path: &PathInProject, document: &Document, changes: &Changes) {
    let mut shown = std::mem::take(&mut *world.resource_mut::<ShownScene>());
    for thing in &changes.added {
        let entity = world.spawn_empty().id();
        shown.things.insert(*thing, entity);
        shown.entities.insert(entity, *thing);
    }
    let left_out = {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let server = world.resource::<AssetServer>().clone();
        let mut builder = Builder::new(&registry, &server, document);
        shown.names.follow(document, changes);
        let new = changes.added.iter().chain(&changes.moved);
        let new: Vec<ThingId> = new.copied().collect();
        place::place(world, &shown, document, &new);
        builder.look_at_owners(&new);
        for thing in &changes.added {
            builder.make(world, &mut shown, *thing);
        }
        for changed in &changes.parts {
            builder.make_again(world, &mut shown, changed.thing, &changed.keys);
        }
        // A value can point to a name that another thing has now.
        for (thing, keys) in shown.names.pointers_to_follow(document, changes) {
            builder.make_again(world, &mut shown, thing, &keys);
        }
        builder.left_out
    };
    place::remove(world, &mut shown, &changes.removed);
    tell(world, path, &mut shown, left_out);
    world.insert_resource(shown);
}

/// Tells what is not in the view, and what the user did not hear yet.
fn tell(world: &mut World, path: &PathInProject, shown: &mut ShownScene, found: LeftOut) {
    let new = shown.told.add(found);
    let mut problems = world.resource_mut::<Problems>();
    for trouble in new.explain() {
        problems.add(Some(path.clone()), trouble);
    }
}

/// Finds the files that some things name, before any of them is read.
fn files_of(
    document: &Document,
    things: &[ThingId],
    changed: &[wrensmith_scene::PartsChanged],
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut look = |part: PartView<'_>| {
        // Most parts have no text at all, and reading them takes time.
        if part.text().raw().contains('"')
            && let Some(part) = part.read()
            && let PartKind::Component { fields, .. } = &part.kind
        {
            names.extend(texts_in(fields).filter_map(|text| {
                let path = file_path(text)?;
                Some(name_of(path.path()))
            }));
        }
    };
    let all = things.iter().filter_map(|thing| document.thing(*thing));
    all.flat_map(|thing| thing.parts()).for_each(&mut look);
    for changed in changed {
        let parts = document.thing(changed.thing).into_iter();
        let parts = parts.flat_map(|thing| thing.parts());
        parts
            .filter(|part| changed.keys.contains(part.key().raw()))
            .for_each(&mut look);
    }
    names
}

/// Goes through the texts in some values. Some of them are the paths of files.
fn texts_in<'v>(fields: &'v Fields<'_>) -> impl Iterator<Item = &'v str> {
    let mut waiting: Vec<&Value<'_>> = values_in(fields).collect();
    std::iter::from_fn(move || {
        while let Some(value) = waiting.pop() {
            match &value.kind {
                ValueKind::Text(text) => return Some(&**text),
                ValueKind::Type { fields, .. } => waiting.extend(values_in(fields)),
                ValueKind::Tuple { values, .. } => {
                    waiting.extend(values.iter().map(|listed| &listed.value));
                }
                _ => {}
            }
        }
        None
    })
}

fn values_in<'v, 't>(fields: &'v Fields<'t>) -> impl Iterator<Item = &'v Value<'t>> + use<'v, 't> {
    let (named, listed) = match fields {
        Fields::None => (None, None),
        Fields::Named { values, .. } => (Some(values), None),
        Fields::Listed { values, .. } => (None, Some(values)),
    };
    let named = named.into_iter().flatten().map(|named| &named.value);
    named.chain(listed.into_iter().flatten().map(|listed| &listed.value))
}
