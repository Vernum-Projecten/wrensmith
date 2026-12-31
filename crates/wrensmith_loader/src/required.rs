// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Components that are there because Rust code put them over a file, or because another one needs them.

use std::any::TypeId;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use bevy::asset::AssetServer;
use bevy::ecs::archetype::Archetype;
use bevy::ecs::change_detection::Tick;
use bevy::ecs::component::{ComponentId, ComponentInfo, Components};
use bevy::ecs::entity::Entity;
use bevy::ecs::name::Name;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::world::{EntityRef, World};
use bevy::reflect::{PartialReflect, TypeRegistry};

use crate::build::Brought;
use crate::flat::{FlatComponent, FlatThing, FlatValue};

/// A component that came over the file when a scene was spawned.
#[derive(Clone, Debug)]
pub(crate) struct Given {
    kind: TypeId,
    /// Another component needs it. With this value it can have come only for that one, and then the code says
    /// nothing about it.
    needed: Option<Arc<dyn PartialReflect>>,
}

/// Finds what came over the components of the file between two moments.
pub(crate) fn given(
    components: &Components,
    registry: &TypeRegistry,
    thing: EntityRef<'_>,
    (dressed, now): (Tick, Tick),
) -> Vec<Given> {
    let ids = thing.archetype().components().iter().copied();
    let given = ids.filter_map(|id| {
        let kind = components.get_info(id)?.type_id()?;
        let ticks = thing.get_change_ticks_by_id(id)?;
        if !ticks.is_changed(dressed, now) {
            return None;
        }
        let component = registry.get_type_data::<ReflectComponent>(kind);
        if component.is_none() && kind != TypeId::of::<Name>() {
            // No file can have it.
            return None;
        }
        // Bevy brings only what is not there yet.
        let is_needed = ticks.is_added(dressed, now)
            && needing(components, thing.archetype(), id).next().is_some();
        let value = component.filter(|_| is_needed);
        let value = value.and_then(|component| component.reflect(thing)?.reflect_clone().ok());
        let needed = value.map(|value| Arc::from(value.into_partial_reflect()));
        Some(Given { kind, needed })
    });
    given.collect()
}

/// Returns the components that the code gave a thing. The game shows them as the code has them, whatever the
/// file says. `kinds` are those where that has to be sure.
pub(crate) fn of_code(
    world: &mut World,
    registry: &TypeRegistry,
    thing: Entity,
    kinds: impl Iterator<Item = TypeId>,
    by_code: &mut Vec<Given>,
) -> HashSet<TypeId> {
    let mut unsure = Vec::new();
    for kind in kinds {
        let Some(at) = by_code.iter().position(|given| given.kind == kind) else {
            continue;
        };
        let needed = by_code.get(at).and_then(|given| given.needed.clone());
        match needed.map(|value| comes_by_itself(world, registry, thing, kind, &*value)) {
            Some(Origin::Needed) => {
                by_code.swap_remove(at);
                continue;
            }
            Some(Origin::Unknown) => {
                unsure.push(kind);
                continue;
            }
            Some(Origin::Code) | None => {}
        }
        if let Some(given) = by_code.get_mut(at) {
            given.needed = None;
        }
    }
    let sure = by_code.iter().filter(|given| given.needed.is_none());
    sure.map(|given| given.kind).chain(unsure).collect()
}

/// Where the value of a component around a file is from.
enum Origin {
    /// Another component needs it, and Bevy gives it this value.
    Needed,
    Code,
    /// The game has a value that Bevy cannot copy, so it cannot be taken off to look. It stays as it is.
    Unknown,
}

/// What a thing has of a component.
enum Held {
    Nothing,
    /// It is there, and Bevy cannot copy it.
    NotCopied,
    Value(Box<dyn PartialReflect>),
}

impl Held {
    fn value(self) -> Option<Box<dyn PartialReflect>> {
        match self {
            Self::Value(value) => Some(value),
            Self::Nothing | Self::NotCopied => None,
        }
    }
}

/// Finds whether Bevy gives a thing this value by itself, because another component needs it. Only Bevy knows
/// the value, so it makes the component once more.
fn comes_by_itself(
    world: &mut World,
    registry: &TypeRegistry,
    thing: Entity,
    kind: TypeId,
    value: &dyn PartialReflect,
) -> Origin {
    let Some(component) = registry.get_type_data::<ReflectComponent>(kind) else {
        return Origin::Code;
    };
    let now = match held(world, component, thing) {
        Held::NotCopied => return Origin::Unknown,
        now => now.value(),
    };
    if let Ok(mut thing) = world.get_entity_mut(thing) {
        component.remove(&mut thing);
    }
    bring_back(world, registry, thing, kind);
    let new = held(world, component, thing).value();
    if new.is_some_and(|new| new.reflect_partial_eq(value) == Some(true)) {
        return Origin::Needed;
    }
    if let (Some(now), Ok(mut thing)) = (now, world.get_entity_mut(thing)) {
        component.insert(&mut thing, &*now, registry);
    }
    Origin::Code
}

fn held(world: &World, component: &ReflectComponent, thing: Entity) -> Held {
    let thing = world.get_entity(thing).ok();
    let Some(value) = thing.and_then(|thing| component.reflect(thing)) else {
        return Held::Nothing;
    };
    match value.reflect_clone() {
        Ok(value) => Held::Value(value.into_partial_reflect()),
        Err(_) => Held::NotCopied,
    }
}

/// Brings back a component that was removed, with the value from Bevy, when something still needs it.
pub(crate) fn bring_back(world: &mut World, registry: &TypeRegistry, thing: Entity, kind: TypeId) {
    let Some(component) = registry.get_type_data::<ReflectComponent>(kind) else {
        return;
    };
    let id = component.register_component(world);
    let Ok(there) = world.get_entity(thing) else {
        return;
    };
    if there.contains_id(id) {
        return;
    }
    let components = world.components();
    let needs = {
        let mut needs = needing(components, there.archetype(), id);
        needs.find_map(|id| components.get_info(id)?.type_id())
    };
    if let Some(needs) = needs {
        put_again(world, registry, thing, needs);
    }
}

/// Puts a component on its thing once more, as it is. Bevy gives a component what it needs only then.
fn put_again(world: &mut World, registry: &TypeRegistry, thing: Entity, kind: TypeId) {
    if let Some(component) = registry.get_type_data::<ReflectComponent>(kind)
        && let Held::Value(value) = held(world, component, thing)
    {
        insert_with(world, registry, thing, component, &*value);
    }
}

/// A component that something else in the file brings now.
pub(crate) struct Again {
    kind: TypeId,
    /// The value that Bevy gave it before. Nothing when the game has no say in it.
    before: Option<Arc<dyn PartialReflect>>,
    /// What the game had. It can have removed the component.
    of_game: Option<Box<dyn PartialReflect>>,
}

/// Removes what components of a file brought, when another one brings it now or none. Then gives the thing what
/// its components that stay bring. Those that change or come do it themselves.
///
/// `gone` are the components that the file does not have any more, and that are removed already. Call
/// [`keep_what_the_game_did`] with the answer when all components of the file are there.
pub(crate) fn follow_what_is_brought(
    world: &mut World,
    registry: &TypeRegistry,
    thing: Entity,
    (old, new): (&FlatThing, &FlatThing),
    gone: &[TypeId],
    is_fixed: impl Fn(TypeId) -> bool,
    is_changed: impl Fn(TypeId) -> bool,
) -> Vec<Again> {
    let (before, now) = (order(old), order(new));
    let mut again: Vec<Again> = Vec::new();
    if before == now {
        return again;
    }
    let before = bringers(world, registry, &before);
    let now = bringers(world, registry, &now);
    let brought = world.get::<Brought>(thing);
    let brought = brought.map_or_else(BTreeMap::new, |brought| brought.0.clone());
    for (id, value) in brought {
        let kind = world
            .components()
            .get_info(id)
            .and_then(ComponentInfo::type_id);
        let Some(kind) = kind.filter(|kind| !is_fixed(*kind)) else {
            continue;
        };
        if !before.contains_key(&kind) || before.get(&kind) == now.get(&kind) {
            continue;
        }
        let component = registry.get_type_data::<ReflectComponent>(kind);
        let of_game = component.map_or(Held::Nothing, |component| held(world, component, thing));
        // What the file itself said before is not what the game did.
        let is_only_brought = now.contains_key(&kind) && !gone.contains(&kind);
        let bringer = now.get(&kind).filter(|bringer| !is_changed(**bringer));
        let bringer = bringer.and_then(|it| registry.get_type_data::<ReflectComponent>(*it));
        let is_unknown = value.is_none()
            || matches!(of_game, Held::NotCopied)
            || bringer.is_some_and(|it| matches!(held(world, it, thing), Held::NotCopied));
        if is_only_brought && is_unknown {
            // Nobody can say whether the value is another one now, or nobody can give it back. So the game
            // keeps what it has.
            continue;
        }
        if let Ok(mut thing) = world.get_entity_mut(thing) {
            thing.remove_by_id(id);
            if let Some(mut brought) = thing.get_mut::<Brought>() {
                brought.0.remove(&id);
            }
            again.push(Again {
                kind,
                before: value.filter(|_| is_only_brought),
                of_game: of_game.value(),
            });
        }
    }
    let lost: Vec<TypeId> = gone
        .iter()
        .copied()
        .chain(again.iter().map(|it| it.kind))
        .collect();
    for kind in lost {
        match now.get(&kind) {
            Some(bringer) if is_changed(*bringer) => {}
            Some(bringer) => put_again(world, registry, thing, *bringer),
            // Something from the code or the game can still need it.
            None => bring_back(world, registry, thing, kind),
        }
    }
    again
}

/// Gives back what the game did with the components that come from something else in the file now. When that
/// brings another value, the file changed, and its value stays.
pub(crate) fn keep_what_the_game_did(
    world: &mut World,
    registry: &TypeRegistry,
    thing: Entity,
    again: Vec<Again>,
) {
    for Again {
        kind,
        before,
        of_game,
    } in again
    {
        let (Some(before), Some(component)) =
            (before, registry.get_type_data::<ReflectComponent>(kind))
        else {
            continue;
        };
        let now = held(world, component, thing).value();
        let is_other = now.is_none_or(|now| now.reflect_partial_eq(&*before) == Some(false));
        if let Ok(mut thing) = world.get_entity_mut(thing)
            && !is_other
        {
            match of_game {
                Some(value) => component.insert(&mut thing, &*value, registry),
                None => component.remove(&mut thing),
            }
        }
    }
}

/// Returns the components of a thing in the order in which they come to it.
fn order(thing: &FlatThing) -> Vec<TypeId> {
    let is_last = |it: &&FlatComponent| matches!(it.value, FlatValue::Points);
    let (last, first): (Vec<_>, Vec<_>) = thing.components.iter().partition(is_last);
    first.into_iter().chain(last).map(|it| it.kind).collect()
}

/// Finds for each component that others need the first one that brings it.
fn bringers(
    world: &mut World,
    registry: &TypeRegistry,
    kinds: &[TypeId],
) -> HashMap<TypeId, TypeId> {
    let mut found = HashMap::new();
    for kind in kinds {
        let Some(component) = registry.get_type_data::<ReflectComponent>(*kind) else {
            continue;
        };
        let id = component.register_component(world);
        let components = world.components();
        let needs = components.get_info(id).into_iter();
        let needs = needs.flat_map(|about| about.required_components().iter_ids());
        for needed in needs.filter_map(|id| components.get_info(id)?.type_id()) {
            found.entry(needed).or_insert(*kind);
        }
    }
    found
}

/// Puts a component of a file on a thing. While Bevy watches the files, the thing notes what came along.
pub(crate) fn insert_with(
    world: &mut World,
    registry: &TypeRegistry,
    thing: Entity,
    component: &ReflectComponent,
    value: &dyn PartialReflect,
) {
    let brings = brings(world, component, thing);
    // A hook of the game can remove an entity at any moment.
    if let Ok(mut thing) = world.get_entity_mut(thing) {
        component.insert(&mut thing, value, registry);
    }
    if brings.is_empty() {
        return;
    }
    let values = brings.into_iter().map(|id| {
        let kind = world
            .components()
            .get_info(id)
            .and_then(ComponentInfo::type_id);
        let component = kind.and_then(|kind| registry.get_type_data::<ReflectComponent>(kind));
        let value = component.and_then(|component| held(world, component, thing).value());
        (id, value.map(Arc::from))
    });
    let values: Vec<_> = values.collect();
    if let Ok(mut thing) = world.get_entity_mut(thing) {
        let mut brought = thing.entry::<Brought>().or_default();
        brought.get_mut().0.extend(values);
    }
}

/// Returns what a thing gets only because this component needs it.
fn brings(world: &mut World, component: &ReflectComponent, thing: Entity) -> Vec<ComponentId> {
    if !world.resource::<AssetServer>().watching_for_changes() {
        return Vec::new();
    }
    let id = component.register_component(world);
    let (Some(about), Ok(there)) = (world.components().get_info(id), world.get_entity(thing))
    else {
        return Vec::new();
    };
    let needs = about.required_components().iter_ids();
    needs.filter(|id| !there.contains_id(*id)).collect()
}

/// Finds the components of a thing that cannot be there without this one.
fn needing<'a>(
    components: &'a Components,
    there: &'a Archetype,
    needed: ComponentId,
) -> impl Iterator<Item = ComponentId> + 'a {
    there.components().iter().copied().filter(move |id| {
        let about = components.get_info(*id);
        about.is_some_and(|about| {
            let mut needs = about.required_components().iter_ids();
            *id != needed && needs.any(|id| id == needed)
        })
    })
}
