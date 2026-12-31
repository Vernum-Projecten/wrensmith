// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the registry of Bevy knows, for an edit that needs it.

use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::world::World;
use bevy::reflect::{PartialReflect, ReflectMut};
use wrensmith_bsn::{Limits, PartKind, read_part, read_value};
use wrensmith_scene::{Step, Types};

use super::source::Loader;
use wrensmith_loader::values::{Maker, find_type, write};

/// The types that Bevy has registered, and the ones of the game.
pub(crate) struct KnownTypes {
    registry: AppTypeRegistry,
    loader: Loader,
}

impl KnownTypes {
    pub(crate) fn of(world: &World) -> Self {
        Self {
            registry: world.resource::<AppTypeRegistry>().clone(),
            loader: Loader::of(world),
        }
    }
}

impl Types for KnownTypes {
    fn whole_value(
        &self,
        parts: &[&str],
        way: &[Step],
        inside: &[Step],
        value: &str,
    ) -> Option<String> {
        let registry = self.registry.read();
        let mut found = Vec::new();
        for part in parts {
            let part = read_part(part, Limits::default()).ok()?;
            let PartKind::Component { path, fields } = part.kind else {
                return None;
            };
            found.push((path, fields));
        }
        let name = found.first()?.0.type_path();
        let (kind, _) = find_type(&registry, &name)?;
        // A value that points to a thing cannot be written whole, so nobody has to be found.
        let nobody = |_: &str| None;
        let files = self.loader.now();
        let mut maker = Maker::new(&registry, &files, &nobody);
        let mut component = maker.component(kind, &found, None)?;
        let outer = follow(&mut *component, way)?;
        maker.misfits.clear();
        let value = read_value(value, Limits::default()).ok()?;
        maker.write_value(follow(outer, inside)?, &value).ok()?;
        if !maker.misfits.is_empty() {
            return None;
        }
        write(&registry, &files, outer)
    }
}

/// Goes to a value inside another one.
fn follow<'v>(
    mut value: &'v mut dyn PartialReflect,
    way: &[Step],
) -> Option<&'v mut dyn PartialReflect> {
    for step in way {
        value = match (value.reflect_mut(), step) {
            (ReflectMut::Struct(value), Step::Name(name)) => value.field_mut(name)?,
            (ReflectMut::Enum(value), Step::Name(name)) => value.field_mut(name)?,
            (ReflectMut::TupleStruct(value), Step::Number(at)) => value.field_mut(*at)?,
            (ReflectMut::Tuple(value), Step::Number(at)) => value.field_mut(*at)?,
            (ReflectMut::Enum(value), Step::Number(at)) if value.name_at(0).is_none() => {
                value.field_at_mut(*at)?
            }
            _ => return None,
        };
    }
    Some(value)
}
