// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things in the world that stand for the scene in the view.
//!
//! The document is the truth, and this follows it: what is new is made, what changed is made
//! again, and everything else stays as it is.

mod base;
mod build;
mod left_out;
mod lost;
mod names;
mod place;
mod settings;
mod stand;
#[cfg(test)]
mod tests;
mod values;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use bevy::app::App;
use bevy::asset::UntypedAssetId;
use bevy::ecs::entity::{Entity, EntityHashMap};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use bevy::transform::components::Transform;
use tracing::error;
use wrensmith_bsn::PartKind;
use wrensmith_link::message::{Event, PathInProject};
use wrensmith_scene::{Changes, Document, PartView, ThingId};

use super::Files;
use super::files::name_of;
use super::problems::Problems;
use super::source::Loader;
use crate::view::{self, Stand};
use base::{Base, ChangedBases};
use build::Builder;
use left_out::LeftOut;
use names::Names;
pub(super) use stand::stand_again;
pub(super) use values::{look, start_is_whole, start_of, values_of};
use wrensmith_loader::host::{Size, forget_old_places, know_relationships, server_of, set};
use wrensmith_loader::values::{file_path, texts_in};

/// Lets go of models that come too late.
pub(super) fn add_to(app: &mut App) {
    base::add_to(app);
    app.add_observer(build::remove_late_models);
}

/// The things of the scene in the view.
#[derive(Debug, Default, Resource)]
pub(crate) struct ShownScene {
    things: HashMap<ThingId, Entity>,
    entities: EntityHashMap<ThingId>,
    names: Names,
    /// Where the scene has each thing, in what it is in.
    places: HashMap<ThingId, Transform>,
    /// The thing that each one moves along with.
    parents: HashMap<ThingId, ThingId>,
    /// The things that hold the settings of the scene.
    settings: BTreeSet<ThingId>,
    /// The other scenes that things start from.
    bases: HashMap<ThingId, Base>,
    /// How large these are together.
    size_of_bases: Size,
    /// The files that the scene uses. The watch of the files looks at them from its own thread.
    files: Arc<Mutex<HashSet<UntypedAssetId>>>,
    /// The other scenes whose files changed.
    changed: ChangedBases,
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
    let (files, server) = (Arc::clone(&shown.files), server_of(world));
    loading.ask_whether_it_waits(Arc::new(move || {
        let Some(server) = server.upgrade() else {
            return false;
        };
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

/// Makes some things again, because another scene that they start from was read.
pub(super) fn make_again(
    world: &mut World,
    path: &PathInProject,
    document: &Document,
    things: &[ThingId],
) {
    let mut shown = std::mem::take(&mut *world.resource_mut::<ShownScene>());
    // The values of these things are others now, and the scene itself is the same.
    world
        .resource_mut::<Problems>()
        .push(Event::OtherScenesRead {
            scene: path.clone(),
        });
    let left_out = {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        know_relationships(world, &registry);
        let files = Loader::of(world).now();
        let mut builder = Builder::new(&registry, &files, document);
        for thing in things {
            builder.make_anew(world, &mut shown, *thing);
        }
        builder.left_out
    };
    let changed = things.iter().filter_map(|thing| shown.things.get(thing));
    forget_old_places(world, changed.copied());
    tell(world, path, &mut shown, left_out);
    world.insert_resource(shown);
}

/// Tells anew what is not in the view, because what was told can be right since another scene changed.
pub(super) fn tell_again(world: &mut World, path: &PathInProject, document: &Document) {
    let told = world.resource::<ShownScene>().told.explain();
    if told.is_empty() {
        return;
    }
    let left_out = {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let files = Loader::of(world).now().only_names();
        let things = document.all_things();
        look(world, |world, shown: &ShownScene| {
            let mut builder = Builder::new(&registry, &files, document);
            builder.look_at_owners(&things);
            for thing in &things {
                builder.look_at(world, shown, *thing);
            }
            builder.left_out
        })
    };
    let mut problems = world.resource_mut::<Problems>();
    problems.scene_is_over(path, &told);
    let mut shown = std::mem::take(&mut *world.resource_mut::<ShownScene>());
    shown.told = LeftOut::default();
    tell(world, path, &mut shown, left_out);
    world.insert_resource(shown);
}

/// Removes the things of the scene in the view.
pub(super) fn take(world: &mut World) {
    let loading = world.resource::<Files>().loading().clone();
    loading.show(None, &BTreeSet::new());
    set(world, None, Vec::new());
    let mut shown = std::mem::take(&mut *world.resource_mut::<ShownScene>());
    let bases: Vec<ThingId> = shown.bases.keys().copied().collect();
    for thing in bases {
        shown.remove_base(world, thing);
    }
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
    let changes = &*lost::with_lost(world, &mut shown, document, changes);
    for thing in &changes.added {
        let entity = world.spawn_empty().id();
        shown.things.insert(*thing, entity);
        shown.entities.insert(entity, *thing);
    }
    let mut made_again = Vec::new();
    let left_out = {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        know_relationships(world, &registry);
        let files = Loader::of(world).now();
        let mut builder = Builder::new(&registry, &files, document);
        shown.names.follow(document, changes);
        let new = changes.added.iter().chain(&changes.moved);
        let new: Vec<ThingId> = new.copied().collect();
        place::place(world, &mut shown, document, &new);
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
            made_again.push(thing);
        }
        if !changes.moved.is_empty() {
            for thing in shown.with_other_depth(world, document) {
                builder.make_anew(world, &mut shown, thing);
                made_again.push(thing);
            }
        }
        builder.follow_settings(world, &mut shown, changes);
        builder.left_out
    };
    place::remove(world, &mut shown, document, &changes.removed);
    let edited = changes.parts.iter().map(|part| &part.thing);
    let touched = changes.added.iter().chain(&changes.moved).chain(edited);
    let touched = touched.chain(&made_again);
    forget_old_places(
        world,
        touched.filter_map(|thing| shown.things.get(thing).copied()),
    );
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
        {
            names.extend(files_in(&part.kind));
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

/// Finds the files that a part names.
pub(super) fn files_in(part: &PartKind<'_>) -> Vec<String> {
    let name = |text: &str| Some(name_of(file_path(text)?.path()));
    match part {
        PartKind::Component { fields, .. } => texts_in(fields).filter_map(name).collect(),
        PartKind::Scene { file, .. } => name(file).into_iter().collect(),
        _ => Vec::new(),
    }
}
