// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Components that are there because Rust code put them over a file, or because another one needs them.

use std::any::TypeId;
use std::collections::{HashMap, HashSet};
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
    for kind in kinds {
        let Some(at) = by_code.iter().position(|given| given.kind == kind) else {
            continue;
        };
        let needed = by_code.get(at).and_then(|given| given.needed.clone());
        if needed.is_some_and(|value| comes_by_itself(world, registry, thing, kind, &*value)) {
            by_code.swap_remove(at);
            continue;
        }
        if let Some(given) = by_code.get_mut(at) {
            given.needed = None;
        }
    }
    let sure = by_code.iter().filter(|given| given.needed.is_none());
    sure.map(|given| given.kind).collect()
}

/// Whether Bevy gives a thing this value by itself, because another component needs it. Only Bevy knows the
/// value, so it makes the component once more.
fn comes_by_itself(
    world: &mut World,
    registry: &TypeRegistry,
    thing: Entity,
    kind: TypeId,
    value: &dyn PartialReflect,
) -> bool {
    let Some(component) = registry.get_type_data::<ReflectComponent>(kind) else {
        return false;
    };
    let now = value_of(world, component, thing);
    if let Ok(mut thing) = world.get_entity_mut(thing) {
        component.remove(&mut thing);
    }
    bring_back(world, registry, thing, kind);
    let new = value_of(world, component, thing);
    if new.is_some_and(|new| new.reflect_partial_eq(value) == Some(true)) {
        return true;
    }
    if let (Some(now), Ok(mut thing)) = (now, world.get_entity_mut(thing)) {
        component.insert(&mut thing, &*now, registry);
    }
    false
}

fn value_of(
    world: &World,
    component: &ReflectComponent,
    thing: Entity,
) -> Option<Box<dyn PartialReflect>> {
    let value = component.reflect(world.get_entity(thing).ok()?)?;
    Some(value.reflect_clone().ok()?.into_partial_reflect())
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
        && let Some(value) = value_of(world, component, thing)
    {
        insert_with(world, registry, thing, component, &*value);
    }
}

/// Removes what components of a file brought, when another one brings it now or none. Then gives the thing what
/// its components that stay bring. Those that change or come do it themselves.
///
/// `gone` are the components that the file does not have any more, and that are removed already. Returns whether
/// anything else went.
pub(crate) fn follow_what_is_brought(
    world: &mut World,
    registry: &TypeRegistry,
    thing: Entity,
    (old, new): (&FlatThing, &FlatThing),
    gone: &[TypeId],
    is_fixed: impl Fn(TypeId) -> bool,
    is_changed: impl Fn(TypeId) -> bool,
) -> bool {
    let (before, now) = (order(old), order(new));
    if before == now {
        return false;
    }
    let before = bringers(world, registry, &before);
    let now = bringers(world, registry, &now);
    let brought = world.get::<Brought>(thing);
    let brought: Vec<ComponentId> = brought.into_iter().flat_map(|it| &it.0).copied().collect();
    let mut lost = gone.to_vec();
    for id in brought {
        let kind = world
            .components()
            .get_info(id)
            .and_then(ComponentInfo::type_id);
        let Some(kind) = kind.filter(|kind| !is_fixed(*kind)) else {
            continue;
        };
        if before.contains_key(&kind)
            && before.get(&kind) != now.get(&kind)
            && let Ok(mut thing) = world.get_entity_mut(thing)
        {
            thing.remove_by_id(id);
            if let Some(mut brought) = thing.get_mut::<Brought>() {
                brought.0.remove(&id);
            }
            lost.push(kind);
        }
    }
    for kind in &lost {
        match now.get(kind) {
            Some(bringer) if is_changed(*bringer) => {}
            Some(bringer) => put_again(world, registry, thing, *bringer),
            // Something from the code or the game can still need it.
            None => bring_back(world, registry, thing, *kind),
        }
    }
    lost.len() > gone.len()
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
        if !brings.is_empty() {
            let mut brought = thing.entry::<Brought>().or_default();
            brought.get_mut().0.extend(brings);
        }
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
