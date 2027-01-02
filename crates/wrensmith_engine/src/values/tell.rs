// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a value is now.

use bevy::asset::{ReflectHandle, UntypedHandle};
use bevy::ecs::entity::Entity;
use bevy::reflect::{PartialReflect, ReflectRef, TypeRegistry};
use wrensmith_link::message::{SceneText, ThingNumber, ValueNow, WhyLocked};
use wrensmith_loader::values::{Files, write};

/// The most bytes of all values in one answer. A message can hold twice that.
const MOST_BYTES: usize = 8 * 1024 * 1024;

/// What a value without a text counts.
const BYTES_OF_ONE: usize = 16;

/// How deep values can lie in each other. Bevy has none deeper than 8.
const DEEPEST: usize = 32;

/// Turns values of Bevy into what the app shows.
pub(crate) struct Teller<'a> {
    registry: &'a TypeRegistry,
    files: &'a Files,
    /// Finds the thing of the scene that an entity stands for.
    find: &'a dyn Fn(Entity) -> Option<ThingNumber>,
    /// How many bytes still fit.
    room: usize,
}

impl<'a> Teller<'a> {
    pub(crate) fn new(
        registry: &'a TypeRegistry,
        files: &'a Files,
        find: &'a dyn Fn(Entity) -> Option<ThingNumber>,
    ) -> Self {
        Self {
            registry,
            files,
            find,
            room: MOST_BYTES,
        }
    }

    pub(crate) fn tell(&mut self, value: &dyn PartialReflect) -> ValueNow {
        self.tell_in(value, 0)
    }

    fn tell_in(&mut self, value: &dyn PartialReflect, depth: usize) -> ValueNow {
        if depth == DEEPEST || !self.takes(BYTES_OF_ONE) {
            return locked(WhyLocked::TooMuch, String::new());
        }
        if let Some(thing) = value.try_downcast_ref::<Entity>() {
            return ValueNow::Thing((self.find)(*thing));
        }
        if let Some(handle) = self.handle(value) {
            return if self.files.path_of(&handle).is_some() || is_empty(&handle) {
                self.one(value)
            } else {
                locked(WhyLocked::MadeByGame, String::new())
            };
        }
        let inside = depth + 1;
        match value.reflect_ref() {
            ReflectRef::Struct(value) => {
                let fields = (0..value.field_len()).filter_map(|at| value.field_at(at));
                ValueNow::Fields(self.all(fields, inside))
            }
            ReflectRef::TupleStruct(value) => {
                let fields = (0..value.field_len()).filter_map(|at| value.field(at));
                ValueNow::Fields(self.all(fields, inside))
            }
            ReflectRef::Tuple(value) => {
                let fields = (0..value.field_len()).filter_map(|at| value.field(at));
                ValueNow::Fields(self.all(fields, inside))
            }
            ReflectRef::Enum(value) => {
                let values = (0..value.field_len()).filter_map(|at| value.field_at(at));
                ValueNow::Choice {
                    name: value.variant_name().into(),
                    values: self.all(values, inside),
                }
            }
            ReflectRef::List(value) => many(value.len()),
            ReflectRef::Array(value) => many(value.len()),
            ReflectRef::Map(value) => many(value.len()),
            ReflectRef::Set(value) => many(value.len()),
            ReflectRef::Opaque(value) => self.one(value),
        }
    }

    fn all<'v>(
        &mut self,
        values: impl Iterator<Item = &'v dyn PartialReflect>,
        depth: usize,
    ) -> Vec<ValueNow> {
        values.map(|value| self.tell_in(value, depth)).collect()
    }

    /// Writes a value that has no others inside it.
    fn one(&mut self, value: &dyn PartialReflect) -> ValueNow {
        if let Some(text) = write(self.registry, self.files, value) {
            return if self.takes(text.len()) {
                ValueNow::One(text.into())
            } else {
                locked(WhyLocked::TooMuch, String::new())
            };
        }
        let number = value.try_downcast_ref::<f32>().map(|one| f64::from(*one));
        let number = number.or_else(|| value.try_downcast_ref::<f64>().copied());
        // How Bevy describes another value is code, and says nothing to a person.
        number.map_or_else(
            || locked(WhyLocked::NoText, String::new()),
            |number| locked(WhyLocked::NoNumber, format!("{number:?}")),
        )
    }

    fn handle(&self, value: &dyn PartialReflect) -> Option<UntypedHandle> {
        let kind = value.get_represented_type_info()?.type_id();
        let handle = self.registry.get_type_data::<ReflectHandle>(kind)?;
        handle.downcast_handle_untyped(value.try_as_reflect()?.as_any())
    }

    /// Takes room for some bytes, and says whether they fit.
    fn takes(&mut self, bytes: usize) -> bool {
        let left = self.room.checked_sub(bytes);
        self.room = left.unwrap_or_default();
        left.is_some()
    }
}

/// Whether a handle stands for no file.
fn is_empty(handle: &UntypedHandle) -> bool {
    *handle == UntypedHandle::default_for_type(handle.type_id())
}

fn many(values: usize) -> ValueNow {
    ValueNow::Many(u64::try_from(values).unwrap_or(u64::MAX))
}

fn locked(why: WhyLocked, text: String) -> ValueNow {
    let text = SceneText::from(text);
    ValueNow::Locked { why, text }
}
