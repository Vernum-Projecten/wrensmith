// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From a scene to entities, on the way that Bevy has for its own scenes.
//!
//! Bevy spawns the first thing and its children itself, so what `bsn!` puts around a file works as
//! usual. Each of them has one template of ours, which makes its components and everything deeper.
//! What points to another thing comes last, when all of them are there.

use std::any::TypeId;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use bevy::asset::{AssetServer, Handle};
use bevy::ecs::change_detection::Tick;
use bevy::ecs::component::{Component, ComponentId, Components};
use bevy::ecs::entity::Entity;
use bevy::ecs::error::BevyError;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::name::Name;
use bevy::ecs::observer::On;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, SystemChangeTick};
use bevy::ecs::template::{Template, TemplateContext};
use bevy::ecs::world::{EntityRef, EntityWorldMut, World};
use bevy::reflect::{PartialReflect, TypeInfo, TypeRegistration, TypeRegistry};
use bevy::scene::{
    EmptySceneEffect, Ready, ResolveContext, ResolveSceneError, ResolvedScene, Scene, ScenePatch,
};
use tracing::error;

use crate::flat::{Flat, FlatComponent, FlatValue};
use crate::left_out::Notes;
use crate::relation::{Relation, know_relationships};
use crate::required::{Given, given, insert_with, of_code};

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
    /// The moment after the first thing got its components. Rust code around the file comes later.
    dressed: Tick,
    /// What that code gave the first thing. Bevy puts it there before the children come.
    by_code: Option<Vec<Given>>,
}

/// Belongs to each entity of a file while Bevy watches the files.
#[derive(Component)]
pub(crate) struct FileThing {
    pub(crate) flat: Arc<Flat>,
    pub(crate) at: usize,
    /// The entity of the first thing.
    pub(crate) first: Entity,
    /// What Rust code gave the first thing itself.
    pub(crate) by_code: ByCode,
    /// Bevy reads a file again only while somebody has it, and a scene in `bsn!` is gone after its spawn.
    _file: Option<Handle<ScenePatch>>,
}

/// The components that Rust code puts over those of a file, as in `bsn! { :"a.bsn" Size(2) }`.
#[derive(Clone, Debug)]
pub(crate) enum ByCode {
    /// The code comes after this moment. [`note_code`] looks when Bevy is done with the thing.
    After(Tick),
    Known(Vec<Given>),
}

/// The components that a thing got only because one in its file needs them.
#[derive(Component, Default)]
pub(crate) struct Brought(pub(crate) HashSet<ComponentId>);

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
        know_relationships(world, &registry);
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
    if left == 0 {
        point_all(world, flat, &entities, &mut Vec::new());
        let by_code = ByCode::After(world.increment_change_tick());
        finish(world, flat, &entities, &by_code);
    } else {
        let dressed = world.increment_change_tick();
        let spawn = Spawn {
            entities,
            left,
            dressed,
            by_code: None,
        };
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
    let entities = &spawn_of_all.entities;
    let first = entities.first().copied().flatten();
    let dressed = spawn_of_all.dressed;
    let mut by_code = spawn_of_all.by_code.take().unwrap_or_else(|| {
        let now = world.change_tick();
        let first = first.and_then(|first| world.get_entity(first).ok());
        first.map_or_else(Vec::new, |first| {
            given(world.components(), &registry.read(), first, (dressed, now))
        })
    });
    if spawn_of_all.left == 0 {
        point_all(world, flat, entities, &mut by_code);
        finish(world, flat, entities, &ByCode::Known(by_code));
    } else {
        spawn_of_all.by_code = Some(by_code);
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
    insert_with(world, registry, entity, kind, value);
}

/// Whether a component says which thing belongs to which. Call [`know_relationships`] before.
pub fn is_relationship(world: &mut World, kind: &ReflectComponent) -> bool {
    let id = kind.register_component(world);
    let about = world.components().get_info(id);
    about.is_some_and(|about| about.relationship_accessor().is_some())
}

/// Makes the components that point to other things, of those that are wanted.
pub(crate) fn point(
    world: &mut World,
    registry: &TypeRegistry,
    flat: &Flat,
    things: Range<usize>,
    entities: &[Option<Entity>],
    is_wanted: impl Fn(usize, TypeId) -> bool,
) {
    let find = |at: usize| entities.get(at).copied().flatten();
    for at in things {
        let thing = flat.things.get(at).into_iter();
        for component in thing.flat_map(|thing| &thing.components) {
            if let FlatValue::Points = &component.value
                && is_wanted(at, component.kind)
                && let Some(entity) = find(at)
                && let Some(value) = flat.make(registry, component, &find, &mut Notes::default())
            {
                put(world, registry, entity, component, &*value);
            }
        }
    }
}

/// Makes what points to other things, apart from what the code gave the first thing.
fn point_all(
    world: &mut World,
    flat: &Flat,
    entities: &[Option<Entity>],
    by_code: &mut Vec<Given>,
) {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut stay = HashSet::new();
    if let (Some(thing), Some(first)) = (flat.things.first(), entities.first().copied().flatten()) {
        let points = |it: &&FlatComponent| matches!(it.value, FlatValue::Points);
        let kinds = thing.components.iter().filter(points).map(|it| it.kind);
        stay = of_code(world, &registry, first, kinds, by_code);
    }
    let is_wanted = |at: usize, kind| at != 0 || !stay.contains(&kind);
    let things = 0..flat.things.len();
    point(world, &registry, flat, things, entities, is_wanted);
}

/// Notes what Rust code gave a scene, as soon as Bevy is done with it. What comes later is the game.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy gives a system its values so"
)]
pub(crate) fn note_code(
    ready: On<'_, '_, Ready>,
    things: Query<'_, '_, (EntityRef<'_>, &FileThing)>,
    components: &Components,
    registry: Res<'_, AppTypeRegistry>,
    ticks: SystemChangeTick,
    mut commands: Commands<'_, '_>,
) {
    let Ok((entity, FileThing { at: 0, by_code, .. })) = things.get(ready.entity) else {
        return;
    };
    let ByCode::After(dressed) = by_code else {
        return;
    };
    let moments = (*dressed, ticks.this_run());
    let known = ByCode::Known(given(components, &registry.read(), entity, moments));
    let mut entity = commands.entity(ready.entity);
    entity.queue_silenced(move |mut entity: EntityWorldMut<'_>| {
        if let Some(mut thing) = entity.get_mut::<FileThing>() {
            thing.by_code = known;
        }
    });
}

fn finish(world: &mut World, flat: &Arc<Flat>, entities: &[Option<Entity>], by_code: &ByCode) {
    if world.resource::<AssetServer>().watching_for_changes() {
        mark(world, flat, entities, by_code);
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
pub(crate) fn mark(
    world: &mut World,
    flat: &Arc<Flat>,
    entities: &[Option<Entity>],
    by_code: &ByCode,
) {
    let Some(first) = entities.first().copied().flatten() else {
        return;
    };
    let server = world.resource::<AssetServer>();
    let mut file = server.get_handle(flat.path.clone());
    for (at, entity) in entities.iter().enumerate() {
        if let Some(entity) = *entity
            && let Ok(mut entity) = world.get_entity_mut(entity)
        {
            let flat = Arc::clone(flat);
            let by_code = if at == 0 {
                by_code.clone()
            } else {
                ByCode::Known(Vec::new())
            };
            entity.insert(FileThing {
                flat,
                at,
                first,
                by_code,
                _file: file.take(),
            });
        }
    }
}
