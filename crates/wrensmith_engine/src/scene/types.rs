// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the registry of Bevy knows, for an edit that needs it.

use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::world::World;
use bevy::reflect::{PartialReflect, ReflectMut, ReflectRef, TypeRegistry};
use wrensmith_bsn::{LIST, Limits, PartKind, read_part, read_value};
use wrensmith_link::message::PathInProject;
use wrensmith_loader::values::{Files, Maker, find_type, is_part_of_a_thing, write};
use wrensmith_scene::{MissingValue, Step, Types};

use super::source::Loader;
use super::{in_view, shown};

/// The types that Bevy has registered, and the ones of the game.
pub(crate) struct KnownTypes<'w> {
    registry: AppTypeRegistry,
    loader: Loader,
    /// The scene of the things that a question is about.
    scene: Option<(&'w World, &'w PathInProject)>,
}

impl<'w> KnownTypes<'w> {
    pub(crate) fn of(world: &'w World, scene: Option<&'w PathInProject>) -> Self {
        Self {
            registry: world.resource::<AppTypeRegistry>().clone(),
            loader: Loader::of(world),
            scene: scene.map(|scene| (world, scene)),
        }
    }
}

impl Types for KnownTypes<'_> {
    fn whole_value(&self, missing: &MissingValue) -> Option<String> {
        let registry = self.registry.read();
        let mut found = Vec::new();
        for part in &missing.parts {
            let part = read_part(part, Limits::default()).ok()?;
            let PartKind::Component { path, fields } = part.kind else {
                return None;
            };
            found.push((path, fields));
        }
        let of_file = found.first().map(|(path, _)| path.type_path());
        let (kind, _) = find_type(&registry, of_file.as_deref().unwrap_or(&missing.part))?;
        if !is_part_of_a_thing(kind) {
            return None;
        }
        // Nothing here has to be loaded.
        let files = self.loader.now().only_names();
        let start = match missing.thing {
            Some(thing) => {
                let (world, scene) = self.scene?;
                if in_view(world) != Some(scene) {
                    return None;
                }
                Some(shown::start_of(world, (&registry, &files), thing, kind)?)
            }
            None => None,
        };
        // A value that points to a thing cannot be written whole, so nobody has to be found.
        let nobody = |_: &str| None;
        let mut maker = Maker::new(&registry, &files, &nobody);
        let mut component = maker.component(kind, &found, start)?;
        let (way, inside) = missing.field.steps().split_at_checked(missing.outer)?;
        // A row that did not fit is not there, and the ones behind it have other numbers than in the file.
        let has_all_rows = maker.misfits.is_empty();
        let outer = follow(&mut *component, way, has_all_rows)?;
        if let Some(value) = &missing.value {
            maker.misfits.clear();
            let value = read_value(value, Limits::default()).ok()?;
            maker
                .write_value(follow(outer, inside, has_all_rows)?, &value)
                .ok()?;
            if !maker.misfits.is_empty() {
                return None;
            }
        }
        let text = write_around(&registry, &files, outer, inside)?;
        // A file says all rows or none. So a list of another scene is only written when that scene left no row out.
        let is_whole = !text.contains(LIST)
            || (missing.thing.zip(self.scene)).is_none_or(|(thing, (world, _))| {
                shown::start_is_whole(world, (&registry, &files), thing, kind)
            });
        is_whole.then_some(text)
    }
}

/// Writes only what a file needs. Bevy changes the values that a file names, and leaves those beside them as they
/// are. That holds for values with names. A choice and values without names are written whole, because it makes
/// those anew.
fn write_around(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn PartialReflect,
    inside: &[Step],
) -> Option<String> {
    if let (ReflectRef::Struct(fields), [Step::Name(name), inside @ ..]) =
        (value.reflect_ref(), inside)
    {
        let kind = value.get_represented_type_info()?.type_path();
        let value = write_around(registry, files, fields.field(name)?, inside)?;
        return Some(format!("{kind} {{ {name}: {value} }}"));
    }
    write(registry, files, value)
}

/// Goes to a value inside another one.
fn follow<'v>(
    mut value: &'v mut dyn PartialReflect,
    way: &[Step],
    has_all_rows: bool,
) -> Option<&'v mut dyn PartialReflect> {
    for step in way {
        value = match (value.reflect_mut(), step) {
            (ReflectMut::Struct(value), Step::Name(name)) => value.field_mut(name)?,
            (ReflectMut::Enum(value), Step::Name(name)) => value.field_mut(name)?,
            (ReflectMut::TupleStruct(value), Step::Number(at)) => value.field_mut(*at)?,
            (ReflectMut::Tuple(value), Step::Number(at)) => value.field_mut(*at)?,
            (ReflectMut::List(value), Step::Number(at)) if has_all_rows => value.get_mut(*at)?,
            (ReflectMut::Array(value), Step::Number(at)) if has_all_rows => value.get_mut(*at)?,
            (ReflectMut::Enum(value), Step::Number(at)) if value.name_at(0).is_none() => {
                value.field_at_mut(*at)?
            }
            _ => return None,
        };
    }
    Some(value)
}
