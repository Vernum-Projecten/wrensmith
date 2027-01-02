// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The values that belong to a whole scene, such as the background. Bevy calls them resources, and has one of each.
//!
//! Each value that a scene names counts by itself. The last scene that names one wins. When that scene goes, the value goes
//! back to the scene before it, or to what the game had. A resource that a scene brought stays. Nothing else of a resource is touched, because it can hold more
//! than settings: `Time<Virtual>` has its speed and also the time that went by.

use std::any::TypeId;
use std::collections::{BTreeMap, HashMap};
use std::mem;
use std::time::Duration;

use bevy::ecs::component::{Component, ComponentId};
use bevy::ecs::entity::Entity;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::{DeferredWorld, World};
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{GetPath as _, PartialReflect, Reflect, ReflectRef, TypeRegistry};
use bevy::time::{Fixed, Real, Time, Virtual};
use tracing::error;
use wrensmith_bsn::{Fields, ValueKind};

use crate::follow::follows;

/// With a much faster time, one round of the game goes past the longest time that Rust has.
const FASTEST: f64 = 1e9;

/// With much shorter steps, Bevy has so many of them to catch up with that no picture comes any more.
const SHORTEST_STEP: Duration = Duration::from_micros(100);

/// Stands on a thing in a `.bsn` file, and then the resources beside it are settings of the whole scene.
///
/// They count while the scene is there. Those of a scene inside another one do not count.
#[derive(Clone, Component, Copy, Debug, Default, Reflect)]
#[reflect(Component, Default)]
#[type_path = "wrensmith_loader"]
pub struct SceneSettings;

type Value = Box<dyn PartialReflect>;

/// What a scene says about one resource.
#[derive(Debug)]
pub struct Setting {
    kind: TypeId,
    /// The resource as it is when only the scene says something.
    whole: Value,
    /// Each value that the file names, with the way to it in the resource.
    values: Vec<(String, Value)>,
}

impl Setting {
    /// Takes the values out of a resource that `fields` name. A file can name one resource several times.
    #[must_use]
    pub fn new(kind: TypeId, whole: Value, fields: &[Fields<'_>]) -> Self {
        let mut values: Vec<(String, Value)> = Vec::new();
        for fields in fields {
            named(fields, &*whole, "", &mut |path, value| {
                values.retain(|(known, _)| *known != path);
                values.push((path, value));
            });
        }
        Self {
            kind,
            whole,
            values,
        }
    }
}

/// The resources that scenes set.
#[derive(Debug, Default, Resource)]
pub(crate) struct Settings {
    held: BTreeMap<TypeId, Held>,
    /// How many scenes got a number.
    scenes: u64,
}

#[derive(Debug, Default)]
struct Held {
    /// What the values were before any scene.
    before: HashMap<String, Value>,
    /// The scene that came last stands at the end.
    scenes: Vec<(Scene, Vec<Said>)>,
}

/// A scene in the order in which they came. The view of an editor has no entity for its scene.
type Scene = (u64, Option<Entity>);

#[derive(Debug)]
struct Said {
    path: String,
    /// As in the file.
    in_file: Value,
    /// As it was when a later scene took its place. The game can have changed it before that.
    left: Value,
}

/// Belongs to the first thing of a scene with settings. While files are followed each scene has it, because one can get its
/// first setting later and still counts from when it came.
#[derive(Component)]
#[component(on_discard = scene_goes)]
struct Sets(u64);

fn scene_goes(mut world: DeferredWorld<'_>, about: HookContext) {
    let scene = about.entity;
    let mut commands = world.commands();
    commands.queue(move |world: &mut World| set(world, Some(scene), Vec::new()));
}

/// Says what a scene sets now, and nothing when it goes. A value with the same words as before stays as the game has it.
pub fn set(world: &mut World, scene: Option<Entity>, settings: Vec<Setting>) {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let scene = (number(world, scene, !settings.is_empty()), scene);
    let settings = in_one(settings);
    let mut all = mem::take(&mut world.get_resource_or_init::<Settings>().held);
    for (kind, held) in &mut all {
        if !settings.iter().any(|it| it.kind == *kind)
            && let Some(mut resource) = Access::to(world, &registry, *kind)
        {
            held.forget(&mut resource, scene);
        }
    }
    for setting in settings {
        let Some(mut resource) = Access::to(world, &registry, setting.kind) else {
            continue;
        };
        let held = all.entry(setting.kind).or_insert_with(|| {
            resource.bring(&*setting.whole);
            Held::default()
        });
        held.follow(&mut resource, scene, setting.values);
    }
    all.retain(|_, held| !held.scenes.is_empty());
    world.get_resource_or_init::<Settings>().held = all;
}

/// Returns which scene of all it is, from 1 on.
fn number(world: &mut World, scene: Option<Entity>, has_settings: bool) -> u64 {
    let Some(scene) = scene.filter(|scene| world.get_entity(*scene).is_ok()) else {
        return 0;
    };
    if let Some(Sets(number)) = world.get::<Sets>(scene) {
        return *number;
    }
    if !has_settings && !follows(world) {
        return 0;
    }
    let mut settings = world.get_resource_or_init::<Settings>();
    settings.scenes = settings.scenes.saturating_add(1);
    let number = settings.scenes;
    world.entity_mut(scene).insert(Sets(number));
    number
}

/// Puts what several things of a scene say about one resource together. The last one in the file wins.
fn in_one(settings: Vec<Setting>) -> Vec<Setting> {
    let mut all: Vec<Setting> = Vec::new();
    for mut setting in settings {
        setting.values.retain(|(path, value)| {
            let fits = !stops_the_game(setting.kind, path, &**value);
            if !fits {
                error!("{value:?} is left out, because the time of the game cannot run with it");
            }
            fits
        });
        let Some(known) = all.iter_mut().find(|it| it.kind == setting.kind) else {
            all.push(setting);
            continue;
        };
        for (path, value) in setting.values {
            known.values.retain(|(known, _)| *known != path);
            known.values.push((path, value));
        }
    }
    all
}

/// Whether Bevy panics or never ends with this value. Its own functions check that, and a file goes past them.
fn stops_the_game(kind: TypeId, path: &str, value: &dyn PartialReflect) -> bool {
    if kind == TypeId::of::<Time<Virtual>>() && path.ends_with("relative_speed") {
        let speed = value.try_downcast_ref::<f64>();
        return speed.is_some_and(|speed| !(0.0..=FASTEST).contains(speed));
    }
    let Some(length) = value.try_downcast_ref::<Duration>() else {
        return false;
    };
    let times = [
        TypeId::of::<Time>(),
        TypeId::of::<Time<Real>>(),
        TypeId::of::<Time<Virtual>>(),
        TypeId::of::<Time<Fixed>>(),
    ];
    // Bevy divides by this one.
    let is_divided = times.contains(&kind) && path.ends_with("wrap_period");
    let is_step = kind == TypeId::of::<Time<Fixed>>() && path.ends_with("timestep");
    (is_divided && length.is_zero()) || (is_step && *length < SHORTEST_STEP)
}

impl Held {
    fn follow(&mut self, resource: &mut Access<'_>, scene: Scene, new: Vec<(String, Value)>) {
        let at = self.scenes.iter().position(|(known, _)| known.1 == scene.1);
        let at = at.unwrap_or_else(|| {
            let at = self.scenes.partition_point(|(known, _)| known.0 < scene.0);
            self.scenes.insert(at, (scene, Vec::new()));
            at
        });
        let old = self.scenes.get(at).into_iter().flat_map(|(_, old)| old);
        let gone = old.filter(|old| !new.iter().any(|(path, _)| *path == old.path));
        let gone: Vec<String> = gone.map(|old| old.path.clone()).collect();
        for path in gone {
            self.take_back(resource, at, &path);
        }
        for (path, said) in new {
            self.say(resource, at, &path, said);
        }
    }

    /// Takes all of a scene back. The resource itself stays, because a system of the game can need it by then.
    fn forget(&mut self, resource: &mut Access<'_>, scene: Scene) {
        let Some(at) = self.scenes.iter().position(|(known, _)| known.1 == scene.1) else {
            return;
        };
        self.follow(resource, scene, Vec::new());
        self.scenes.remove(at);
    }

    fn say(&mut self, resource: &mut Access<'_>, at: usize, path: &str, said: Value) {
        let (Some(left), Some(copy)) = (copy(&*said), copy(&*said)) else {
            return;
        };
        let is_covered = self.is_covered(at, path);
        if let Some(known) = find(&mut self.scenes, at, path) {
            if known.in_file.reflect_partial_eq(&*said) == Some(true) {
                return;
            }
            (known.in_file, known.left) = (said, left);
        } else {
            if !is_covered && let Some(now) = resource.read(path) {
                if let Some(below) = self.below(at, path) {
                    below.left = now;
                } else {
                    self.before.insert(path.to_owned(), now);
                }
            }
            let new = Said {
                path: path.to_owned(),
                in_file: said,
                left,
            };
            if let Some((_, all)) = self.scenes.get_mut(at) {
                all.push(new);
            }
        }
        if !is_covered {
            resource.write(path, copy);
        }
    }

    fn take_back(&mut self, resource: &mut Access<'_>, at: usize, path: &str) {
        if let Some((_, all)) = self.scenes.get_mut(at) {
            all.retain(|it| it.path != path);
        }
        if self.is_covered(at, path) {
            return;
        }
        let below = self.below(at, path).and_then(|below| copy(&*below.left));
        if let Some(value) = below.or_else(|| self.before.remove(path)) {
            resource.write(path, value);
        }
    }

    /// Finds the value in the scenes before this one.
    fn below(&mut self, at: usize, path: &str) -> Option<&mut Said> {
        let before = self.scenes.iter_mut().take(at).rev();
        before.flat_map(|(_, all)| all).find(|it| it.path == path)
    }

    /// Whether a later scene names the value too.
    fn is_covered(&self, at: usize, path: &str) -> bool {
        let later = self.scenes.iter().skip(at.saturating_add(1));
        later.flat_map(|(_, all)| all).any(|it| it.path == path)
    }
}

fn find<'a>(scenes: &'a mut [(Scene, Vec<Said>)], at: usize, path: &str) -> Option<&'a mut Said> {
    let (_, all) = scenes.get_mut(at)?;
    all.iter_mut().find(|it| it.path == path)
}

/// A resource of the game.
struct Access<'a> {
    world: &'a mut World,
    registry: &'a TypeRegistry,
    kind: TypeId,
    component: &'a ReflectComponent,
    id: ComponentId,
}

impl<'a> Access<'a> {
    fn to(world: &'a mut World, registry: &'a TypeRegistry, kind: TypeId) -> Option<Self> {
        let component = registry.get_type_data::<ReflectComponent>(kind)?;
        let id = component.register_component(world);
        let about = world.components().get_info(id)?;
        if !about.mutable() {
            // Bevy panics when something changes it.
            error!(
                "`{}` cannot be a setting of a scene, because it is immutable",
                about.name()
            );
            return None;
        }
        Some(Self {
            world,
            registry,
            kind,
            component,
            id,
        })
    }

    fn entity(&self) -> Option<Entity> {
        let entity = self.world.resource_entities().get(self.id)?;
        let there = self.world.get_entity(entity).ok()?;
        self.component.contains(there).then_some(entity)
    }

    /// Gives the game the resource when it has none.
    fn bring(&mut self, whole: &dyn PartialReflect) {
        if self.entity().is_some() {
            return;
        }
        let entity = self.world.resource_entities().get(self.id);
        let entity = entity.unwrap_or_else(|| self.world.spawn_empty().id());
        // With its start values, a value that another scene names too has something to go back to.
        let start = self.registry.get_type_data::<ReflectDefault>(self.kind);
        let start = start.map(ReflectDefault::default);
        let start = start
            .as_deref()
            .map_or(whole, |start| start.as_partial_reflect());
        if let Ok(mut entity) = self.world.get_entity_mut(entity) {
            self.component.insert(&mut entity, start, self.registry);
        }
    }

    fn read(&self, path: &str) -> Option<Value> {
        let entity = self.world.get_entity(self.entity()?).ok()?;
        copy(self.component.reflect(entity)?.reflect_path(path).ok()?)
    }

    /// Does nothing when the game took the resource away.
    fn write(&mut self, path: &str, value: Value) {
        let Some(entity) = self.entity() else {
            return;
        };
        let Ok(entity) = self.world.get_entity_mut(entity) else {
            return;
        };
        let Some(mut resource) = self.component.reflect_mut(entity) else {
            return;
        };
        let Ok(place) = resource.reflect_path_mut(path) else {
            return;
        };
        let value = match (place.try_as_reflect_mut(), value.try_into_reflect()) {
            // `apply` leaves the end of a longer list.
            (Some(place), Ok(value)) => match place.set(value) {
                Ok(()) => return,
                Err(value) => value.into_partial_reflect(),
            },
            (_, Ok(value)) => value.into_partial_reflect(),
            (_, Err(value)) => value,
        };
        if let Err(problem) = place.try_apply(&*value) {
            error!("a setting of a scene is left out: {problem}");
        }
    }
}

fn copy(value: &dyn PartialReflect) -> Option<Value> {
    let whole = value
        .reflect_clone()
        .map(<dyn Reflect>::into_partial_reflect);
    whole.or_else(|_| value.to_dynamic()).ok()
}

/// Finds the values that a file names. One with parts of its own is never one value, so two scenes that name other parts
/// of it do not meet.
fn named(
    fields: &Fields<'_>,
    value: &dyn PartialReflect,
    path: &str,
    found: &mut dyn FnMut(String, Value),
) {
    let mut inside = |kind: &ValueKind<'_>, value: &dyn PartialReflect, path: String| match kind {
        ValueKind::Type { fields, .. } if !matches!(fields, Fields::None) => {
            named(fields, value, &path, found);
        }
        _ => all_in(value, path, found),
    };
    match (fields, value.reflect_ref()) {
        (Fields::Named { values, .. }, ReflectRef::Struct(whole)) => {
            for field in values {
                if let Some(value) = whole.field(field.name) {
                    inside(&field.value.kind, value, format!("{path}.{}", field.name));
                }
            }
        }
        (Fields::Listed { values, .. }, ReflectRef::TupleStruct(whole)) => {
            for (at, field) in values.iter().enumerate() {
                if let Some(value) = whole.field(at) {
                    inside(&field.value.kind, value, format!("{path}.{at}"));
                }
            }
        }
        // Only the name of a resource says nothing about its values.
        (Fields::None, _) if path.is_empty() => {}
        _ => all_in(value, path.to_owned(), found),
    }
}

fn all_in(value: &dyn PartialReflect, path: String, found: &mut dyn FnMut(String, Value)) {
    match value.reflect_ref() {
        ReflectRef::Struct(whole) if whole.field_len() > 0 => {
            for (name, value) in whole.iter_fields() {
                all_in(value, format!("{path}.{name}"), found);
            }
        }
        ReflectRef::TupleStruct(whole) if whole.field_len() > 0 => {
            for (at, value) in whole.iter_fields().enumerate() {
                all_in(value, format!("{path}.{at}"), found);
            }
        }
        _ => {
            if let Some(value) = copy(value) {
                found(path, value);
            }
        }
    }
}
