// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a list such as `Children [...]` means to Bevy.

use std::any::TypeId;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::structs::DynamicStruct;
use bevy::reflect::tuple_struct::DynamicTupleStruct;
use bevy::reflect::{
    PartialReflect, ReflectFromReflect, ReflectMut, ReflectRef, TypeInfo, TypeRegistration,
    TypeRegistry,
};

/// How a thing belongs to another one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum Relation {
    Child,
    /// A relationship of the game, by the type of its list.
    Other(TypeId),
    /// One that nobody here knows. The things are there, and belong to nothing.
    Unknown,
}

impl Relation {
    pub(crate) fn find(registry: &TypeRegistry, name: &str) -> Result<Self, &'static str> {
        let kind = registry.get_with_type_path(name);
        let kind = kind.ok_or("the game has no such type, or it lacks `#[derive(Reflect)]`")?;
        if kind.type_id() == TypeId::of::<Children>() {
            return Ok(Self::Child);
        }
        if kind.data::<ReflectComponent>().is_none() {
            return Err("it is no list of things, or it lacks `#[reflect(Component)]`");
        }
        Ok(Self::Other(kind.type_id()))
    }

    /// Puts a thing in the list of another one.
    pub(crate) fn join(
        self,
        world: &mut World,
        registry: &TypeRegistry,
        thing: Entity,
        owner: Entity,
    ) -> Result<(), &'static str> {
        let list = match self {
            Self::Child => {
                if let Ok(mut thing) = world.get_entity_mut(thing) {
                    thing.insert(ChildOf(owner));
                }
                return Ok(());
            }
            Self::Unknown => return Ok(()),
            Self::Other(list) => list,
        };
        let kind = counterpart(world, registry, list)
            .ok_or("the game does not have both sides of this relationship")?;
        let made = pointing_to(kind, owner)
            .ok_or("the side of this relationship that points needs a default")?;
        if let Some(component) = kind.data::<ReflectComponent>()
            && let Ok(mut thing) = world.get_entity_mut(thing)
        {
            component.insert(&mut thing, &*made, registry);
        }
        Ok(())
    }

    /// Returns what is in the list of a thing. Nothing for a collection of the game that has no order, or
    /// that nobody can look into.
    pub(crate) fn listed(
        self,
        world: &World,
        registry: &TypeRegistry,
        owner: Entity,
    ) -> Option<Vec<Entity>> {
        let owner = world.get_entity(owner).ok()?;
        let list = match self {
            Self::Child => return Some(owner.get::<Children>()?.iter().copied().collect()),
            Self::Unknown => return None,
            Self::Other(list) => registry.get_type_data::<ReflectComponent>(list)?,
        };
        match list.reflect(owner)?.reflect_ref() {
            ReflectRef::TupleStruct(list) => list.iter_fields().find_map(entities_of),
            ReflectRef::Struct(list) => {
                let mut fields = list.iter_fields();
                fields.find_map(|(_, field)| entities_of(field))
            }
            _ => None,
        }
    }

    /// Puts the list of a thing in this order. It has to hold the same things.
    pub(crate) fn sort(
        self,
        world: &mut World,
        registry: &TypeRegistry,
        owner: Entity,
        order: &[Entity],
    ) {
        let list = match self {
            Self::Child => {
                if let Ok(mut owner) = world.get_entity_mut(owner) {
                    owner.replace_children(order);
                }
                return;
            }
            Self::Unknown => return,
            Self::Other(list) => list,
        };
        let kind = counterpart(world, registry, list);
        let Some(kind) = kind.and_then(|kind| kind.data::<ReflectComponent>()) else {
            return;
        };
        // A side that cannot be copied whole would lose something, and then the order stays as it is.
        let sides = order.iter().map(|thing| {
            let side = kind.reflect(world.get_entity(*thing).ok()?)?;
            Some((*thing, side.reflect_clone().ok()?))
        });
        let Some(sides) = sides.collect::<Option<Vec<_>>>() else {
            return;
        };
        for (thing, side) in sides {
            // It comes last in the list when it is put in again.
            if let Ok(mut thing) = world.get_entity_mut(thing) {
                kind.insert(&mut thing, &*side, registry);
            }
        }
    }
}

fn entities_of(field: &dyn PartialReflect) -> Option<Vec<Entity>> {
    let ReflectRef::List(list) = field.reflect_ref() else {
        return None;
    };
    let things = list.iter();
    things
        .map(|thing| thing.try_downcast_ref::<Entity>().copied())
        .collect()
}

/// Finds the component that points to the owner of a list.
fn counterpart<'r>(
    world: &mut World,
    registry: &'r TypeRegistry,
    list: TypeId,
) -> Option<&'r TypeRegistration> {
    let id = registry
        .get_type_data::<ReflectComponent>(list)?
        .register_component(world);
    let about = world.components().get_info(id)?;
    let other = about.relationship_accessor()?.counterpart_id();
    registry.get(world.components().get_info(other)?.type_id()?)
}

/// How many types the registry had when all of them were made known to the world.
#[derive(Resource)]
struct Known(usize);

/// Makes both sides of every relationship known to the world. Before that, Bevy says of neither that it is
/// one.
pub fn know_relationships(world: &mut World, registry: &TypeRegistry) {
    let count = registry.iter().count();
    let known = world.get_resource::<Known>().map(|known| known.0);
    if known == Some(count) {
        return;
    }
    for component in registry
        .iter()
        .filter_map(|kind| kind.data::<ReflectComponent>())
    {
        component.register_component(world);
    }
    world.insert_resource(Known(count));
}

/// Makes the component that points to a thing. Its first field for a thing gets it.
fn pointing_to(kind: &TypeRegistration, owner: Entity) -> Option<Box<dyn PartialReflect>> {
    let is_entity = |field: TypeId| field == TypeId::of::<Entity>();
    let start = kind.data::<ReflectDefault>().map(ReflectDefault::default);
    let start = start.map(PartialReflect::into_partial_reflect);
    let made: Box<dyn PartialReflect> = match kind.type_info() {
        TypeInfo::TupleStruct(info) => {
            let at = info.iter().position(|field| is_entity(field.type_id()))?;
            if let Some(mut start) = start {
                if let ReflectMut::TupleStruct(target) = start.reflect_mut() {
                    target.field_mut(at)?.try_apply(&owner).ok()?;
                }
                start
            } else {
                let mut made = DynamicTupleStruct::default();
                (at == 0).then(|| made.insert(owner))?;
                made.set_represented_type(Some(kind.type_info()));
                Box::new(made)
            }
        }
        TypeInfo::Struct(info) => {
            let field = info.iter().find(|field| is_entity(field.type_id()))?.name();
            if let Some(mut start) = start {
                if let ReflectMut::Struct(target) = start.reflect_mut() {
                    target.field_mut(field)?.try_apply(&owner).ok()?;
                }
                start
            } else {
                let mut made = DynamicStruct::default();
                made.insert(field, owner);
                made.set_represented_type(Some(kind.type_info()));
                Box::new(made)
            }
        }
        _ => return None,
    };
    let made = kind.data::<ReflectFromReflect>()?.from_reflect(&*made)?;
    Some(made.into_partial_reflect())
}
