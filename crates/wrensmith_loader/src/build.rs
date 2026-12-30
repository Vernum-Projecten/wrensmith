// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From a scene to entities, on the way that Bevy has for its own scenes.
//!
//! Bevy spawns the first thing and its children itself, so what `bsn!` puts around a file works as
//! usual. Each of them has one template of ours, which makes its components and everything deeper.
//! What points to another thing comes last, when all of them are there.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use bevy::asset::AssetServer;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::error::BevyError;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::name::Name;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::template::{Template, TemplateContext};
use bevy::ecs::world::World;
use bevy::reflect::{PartialReflect, TypeInfo, TypeRegistration, TypeRegistry};
use bevy::scene::{
    EmptySceneEffect, Ready, ResolveContext, ResolveSceneError, ResolvedScene, Scene,
};
use tracing::error;

use crate::flat::{Flat, FlatComponent, FlatValue};
use crate::relation::Relation;

/// The scene of a file, as Bevy keeps it in a [`ScenePatch`](bevy::scene::ScenePatch).
pub(crate) struct FileScene(pub(crate) Arc<Flat>);

impl Scene for FileScene {
    fn resolve(
        self,
        _: &mut ResolveContext<'_>,
        scene: &mut ResolvedScene,
    ) -> Result<(), ResolveSceneError> {
        let flat = self.0;
        // NOTE: Bevy 0.20.1 keeps looking in this scene for what the children in `bsn!` have too, and
        // panics when it finds it. So only our own template is here, and it writes the name.
        let children = flat.things.iter().enumerate();
        let children = children.filter(|(_, thing)| thing.owner == Some((0, Relation::Child)));
        let children: Vec<usize> = children.map(|(at, _)| at).collect();
        if !children.is_empty() {
            let related = scene.get_or_insert_related_resolved_scenes::<ChildOf>();
            for at in children {
                let mut child = ResolvedScene::default();
                child.insert_template(FromFile::new(&flat, at));
                related.scenes.push(child);
            }
        }
        scene.insert_template(FromFile::new(&flat, 0));
        Ok(())
    }

    fn register_dependencies(&self, _: &mut bevy::scene::SceneDependencies) {}
}

/// Makes a thing of a file, and what is in it.
pub(crate) struct FromFile {
    pub(crate) flat: Arc<Flat>,
    at: usize,
}

impl FromFile {
    fn new(flat: &Arc<Flat>, at: usize) -> Self {
        let flat = Arc::clone(flat);
        Self { flat, at }
    }
}

impl Template for FromFile {
    type Output = EmptySceneEffect;

    fn build_template(
        &self,
        context: &mut TemplateContext<'_, '_>,
    ) -> Result<EmptySceneEffect, BevyError> {
        let entity = context.entity.id();
        context.entity.world_scope(|world| {
            if self.at == 0 {
                begin(world, &self.flat, entity);
            } else {
                go_on(world, &self.flat, self.at, entity);
            }
        });
        Ok(EmptySceneEffect)
    }

    fn clone_template(&self) -> Self {
        Self::new(&self.flat, self.at)
    }
}

/// The scenes that are being spawned. Bevy makes one after the other, so there is one for each file.
#[derive(Default, Resource)]
pub(crate) struct Unfinished(HashMap<usize, Spawn>);

/// One spawn of a scene.
struct Spawn {
    /// The entity of each thing.
    entities: Vec<Option<Entity>>,
    /// How many children of the first thing Bevy still makes.
    left: usize,
}

/// Belongs to each entity of a file while Bevy watches the files.
#[derive(Component)]
pub(crate) struct FileThing {
    pub(crate) flat: Arc<Flat>,
    pub(crate) at: usize,
    /// The entity of the first thing.
    pub(crate) first: Entity,
}

fn key(flat: &Arc<Flat>) -> usize {
    Arc::as_ptr(flat).addr()
}

/// Makes the first thing of a scene. The children come from Bevy.
fn begin(world: &mut World, flat: &Arc<Flat>, entity: Entity) {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let mut entities = vec![None; flat.things.len()];
    if let Some(first) = entities.first_mut() {
        *first = Some(entity);
    }
    let is_child = |owner| owner == Some((0, Relation::Child));
    let owners = flat.things.iter().map(|thing| thing.owner);
    let left = owners.filter(|owner| is_child(*owner)).count();
    {
        let registry = registry.read();
        dress(world, &registry, flat, 0, entity);
        // The other relationships of the first thing are ours.
        let mut at = 1;
        while let Some(thing) = flat.things.get(at) {
            let end = end_of(flat, at);
            if !is_child(thing.owner) {
                spawn(world, &registry, flat, at..end, &mut entities);
            }
            at = end;
        }
    }
    let spawn = Spawn { entities, left };
    if left == 0 {
        finish(world, flat, &spawn.entities);
    } else {
        let mut unfinished = world.resource_mut::<Unfinished>();
        unfinished.0.insert(key(flat), spawn);
    }
}

/// Makes a child of the first thing, with everything in it.
fn go_on(world: &mut World, flat: &Arc<Flat>, at: usize, entity: Entity) {
    let unfinished = world.resource_mut::<Unfinished>().0.remove(&key(flat));
    let Some(mut spawn_of_all) = unfinished else {
        // The first thing failed, and Bevy told why.
        return;
    };
    let registry = world.resource::<AppTypeRegistry>().clone();
    if let Some(place) = spawn_of_all.entities.get_mut(at) {
        *place = Some(entity);
    }
    {
        let registry = registry.read();
        dress(world, &registry, flat, at, entity);
        let inside = at.saturating_add(1)..end_of(flat, at);
        spawn(world, &registry, flat, inside, &mut spawn_of_all.entities);
    }
    spawn_of_all.left = spawn_of_all.left.saturating_sub(1);
    if spawn_of_all.left == 0 {
        finish(world, flat, &spawn_of_all.entities);
    } else {
        let mut unfinished = world.resource_mut::<Unfinished>();
        unfinished.0.insert(key(flat), spawn_of_all);
    }
}

/// Returns where the things end that are in this one.
pub(crate) fn end_of(flat: &Flat, at: usize) -> usize {
    let behind = flat.things.iter().enumerate().skip(at.saturating_add(1));
    let mut behind = behind.filter(|(_, thing)| thing.owner.is_none_or(|(owner, _)| owner < at));
    behind.next().map_or(flat.things.len(), |(end, _)| end)
}

/// Spawns some things that are in things that are there.
pub(crate) fn spawn(
    world: &mut World,
    registry: &TypeRegistry,
    flat: &Flat,
    things: Range<usize>,
    entities: &mut [Option<Entity>],
) {
    for at in things {
        let owner = flat.things.get(at).and_then(|thing| thing.owner);
        let owner = owner.and_then(|(owner, how)| Some(((*entities.get(owner)?)?, how)));
        let entity = world.spawn_empty().id();
        if let Some((owner, relation)) = owner
            && let Err(problem) = relation.join(world, registry, entity, owner)
        {
            error!("{}: a thing stands on its own: {problem}", flat.path);
        }
        dress(world, registry, flat, at, entity);
        if let Some(place) = entities.get_mut(at) {
            *place = Some(entity);
        }
    }
}

/// Gives a thing its name and its components.
fn dress(world: &mut World, registry: &TypeRegistry, flat: &Flat, at: usize, entity: Entity) {
    let Some(thing) = flat.things.get(at) else {
        return;
    };
    if let Some(name) = &thing.name
        && let Ok(mut entity) = world.get_entity_mut(entity)
    {
        entity.insert(Name::new(name.to_string()));
    }
    for component in &thing.components {
        insert(world, registry, entity, component);
    }
}

pub(crate) fn insert(
    world: &mut World,
    registry: &TypeRegistry,
    entity: Entity,
    component: &FlatComponent,
) {
    if let FlatValue::Made(value) = &component.value {
        put(world, registry, entity, component, &**value);
    }
}

fn put(
    world: &mut World,
    registry: &TypeRegistry,
    entity: Entity,
    component: &FlatComponent,
    value: &dyn PartialReflect,
) {
    let Some(kind) = registry.get_type_data::<ReflectComponent>(component.kind) else {
        return;
    };
    // A file could make a circle with it, and Bevy follows a circle for ever.
    if is_relationship(world, kind) {
        let name = registry
            .get(component.kind)
            .map(TypeRegistration::type_info);
        let name = name.map_or("a part", TypeInfo::type_path);
        error!("`{name}` is left out: things belong to each other by a list, such as `Children`");
        return;
    }
    // A hook of the game can remove an entity at any moment.
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        kind.insert(&mut entity, value, registry);
    }
}

/// Whether a component says which thing belongs to which.
pub fn is_relationship(world: &mut World, kind: &ReflectComponent) -> bool {
    let id = kind.register_component(world);
    let about = world.components().get_info(id);
    about.is_some_and(|about| about.relationship_accessor().is_some())
}

/// Makes the components that point to other things.
pub(crate) fn point(
    world: &mut World,
    registry: &TypeRegistry,
    flat: &Flat,
    things: Range<usize>,
    entities: &[Option<Entity>],
) {
    let server = world.resource::<AssetServer>().clone();
    let find = |at: usize| entities.get(at).copied().flatten();
    for at in things {
        let thing = flat.things.get(at).into_iter();
        for component in thing.flat_map(|thing| &thing.components) {
            if let FlatValue::Points = &component.value
                && let Some(entity) = find(at)
                && let Some(value) = flat.make(registry, &server, component, &find, &mut Vec::new())
            {
                put(world, registry, entity, component, &*value);
            }
        }
    }
}

fn finish(world: &mut World, flat: &Arc<Flat>, entities: &[Option<Entity>]) {
    let registry = world.resource::<AppTypeRegistry>().clone();
    point(
        world,
        &registry.read(),
        flat,
        0..flat.things.len(),
        entities,
    );
    if world.resource::<AssetServer>().watching_for_changes() {
        mark(world, flat, entities);
    }
    // Bevy tells it for the first thing and its children. Those deepest inside come first.
    for (at, entity) in entities.iter().enumerate().rev() {
        let owner = flat.things.get(at).and_then(|thing| thing.owner);
        if let Some(entity) = *entity
            && owner.is_some_and(|owner| owner != (0, Relation::Child))
            && world.get_entity(entity).is_ok()
        {
            world.trigger(Ready { entity });
        }
    }
}

/// Notes on each entity which thing of the file it is.
pub(crate) fn mark(world: &mut World, flat: &Arc<Flat>, entities: &[Option<Entity>]) {
    let Some(first) = entities.first().copied().flatten() else {
        return;
    };
    for (at, entity) in entities.iter().enumerate() {
        if let Some(entity) = *entity
            && let Ok(mut entity) = world.get_entity_mut(entity)
        {
            let flat = Arc::clone(flat);
            entity.insert(FileThing { flat, at, first });
        }
    }
}
