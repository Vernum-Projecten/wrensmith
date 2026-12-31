// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Components that are only there because another one needs them.

use std::any::TypeId;

use bevy::ecs::component::ComponentId;
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::world::World;
use bevy::reflect::TypeRegistry;
use bevy::reflect::std_traits::ReflectDefault;

/// Whether a component came only with another one, and nobody gave it a value.
pub(crate) fn is_only_needed(
    world: &mut World,
    registry: &TypeRegistry,
    entity: Entity,
    kind: TypeId,
) -> bool {
    let Some(component) = registry.get_type_data::<ReflectComponent>(kind) else {
        return false;
    };
    let id = component.register_component(world);
    if who_needs(world, entity, id).is_none() {
        return false;
    }
    let usual = registry.get_type_data::<ReflectDefault>(kind);
    let usual = usual.map(ReflectDefault::default);
    let there = world.get_entity(entity).ok();
    let there = there.and_then(|entity| component.reflect(entity));
    usual
        .zip(there)
        .is_some_and(|(usual, there)| there.reflect_partial_eq(&*usual) == Some(true))
}

/// Brings back a component that was removed and that another one needs, with the value from Bevy.
pub(crate) fn bring_back(
    world: &mut World,
    registry: &TypeRegistry,
    entity: Entity,
    removed: &[TypeId],
) {
    for kind in removed {
        let Some(component) = registry.get_type_data::<ReflectComponent>(*kind) else {
            continue;
        };
        let id = component.register_component(world);
        let there = world.get_entity(entity);
        if there.is_ok_and(|entity| entity.contains_id(id)) {
            continue;
        }
        // Bevy gives a component what it needs when it comes, so it comes once more as it is.
        let needs = who_needs(world, entity, id);
        let needs = needs.and_then(|id| world.components().get_info(id)?.type_id());
        let needs = needs.and_then(|kind| registry.get_type_data::<ReflectComponent>(kind));
        let Some(needs) = needs else { continue };
        let value = world.get_entity(entity).ok();
        let value = value.and_then(|entity| needs.reflect(entity)?.reflect_clone().ok());
        if let Some(value) = value
            && let Ok(mut entity) = world.get_entity_mut(entity)
        {
            needs.insert(&mut entity, value.as_partial_reflect(), registry);
        }
    }
}

/// Finds a component of a thing that cannot be there without this one.
fn who_needs(world: &World, entity: Entity, needed: ComponentId) -> Option<ComponentId> {
    let there = world.get_entity(entity).ok()?;
    let mut there = there.archetype().components().iter().copied();
    there.find(|id| {
        let about = world.components().get_info(*id);
        about.is_some_and(|about| {
            let mut needs = about.required_components().iter_ids();
            *id != needed && needs.any(|id| id == needed)
        })
    })
}
