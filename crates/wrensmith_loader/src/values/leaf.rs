// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The values that have no others inside them.

use std::any::TypeId;
use std::ops::{Range, RangeInclusive};

use bevy::reflect::{
    PartialReflect, Reflect, ReflectDeserialize, TypePath, TypeRegistration, TypeRegistry,
};
use serde::de::value::MapDeserializer;
use serde::de::{Deserializer, IntoDeserializer, Visitor};
use serde::forward_to_deserialize_any;
use wrensmith_bsn::{NamedValue, Value, ValueKind};

/// What the reader of a type answers. Nobody sees its text, because ours names the value.
type Unread = serde::de::value::Error;

/// Makes a number, a text or something else that Bevy reads as one value.
///
/// The type reads it itself, so a number that is too large for it is refused.
pub(super) fn make(kind: &TypeRegistration, value: &Value<'_>) -> Option<Box<dyn PartialReflect>> {
    read(kind, Leaf::of(value)?)
}

/// Makes a value from others with names, when Bevy knows them only to its reader, such as the seconds of a
/// `Duration`.
pub(super) fn make_from_named(
    kind: &TypeRegistration,
    values: &[NamedValue<'_>],
) -> Option<Box<dyn PartialReflect>> {
    let values = values.iter().map(|named| {
        let value = Leaf::of(&named.value).filter(|_| !named.is_property)?;
        Some((named.name, value))
    });
    let values: Vec<_> = values.collect::<Option<_>>()?;
    read(kind, MapDeserializer::new(values.into_iter()))
}

fn read<'de>(
    kind: &TypeRegistration,
    from: impl Deserializer<'de>,
) -> Option<Box<dyn PartialReflect>> {
    let made: Box<dyn Reflect> = kind.data::<ReflectDeserialize>()?.deserialize(from).ok()?;
    // NOTE: our own design; the text of `serde` names no place in the scene, and the caller has
    // the value and the type for a better one.
    Some(made.into_partial_reflect())
}

/// One value of a scene, for the reader of a type.
#[derive(Clone, Copy)]
enum Leaf<'a> {
    Int(i128),
    Float(f64),
    Bool(bool),
    Letter(char),
    Text(&'a str),
}

impl<'a> Leaf<'a> {
    fn of(value: &'a Value<'_>) -> Option<Self> {
        Some(match &value.kind {
            ValueKind::Int(number) => Self::Int(*number),
            ValueKind::Float(number) => Self::Float(*number),
            ValueKind::Bool(is_on) => Self::Bool(*is_on),
            ValueKind::Letter(letter) => Self::Letter(*letter),
            ValueKind::Text(text) => Self::Text(text),
            _ => return None,
        })
    }
}

impl<'de> Deserializer<'de> for Leaf<'_> {
    type Error = Unread;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Unread> {
        match self {
            Self::Int(number) => {
                if let Ok(number) = u64::try_from(number) {
                    visitor.visit_u64(number)
                } else if let Ok(number) = i64::try_from(number) {
                    visitor.visit_i64(number)
                } else {
                    visitor.visit_i128(number)
                }
            }
            Self::Float(number) => visitor.visit_f64(number),
            Self::Bool(is_on) => visitor.visit_bool(is_on),
            Self::Letter(letter) => visitor.visit_char(letter),
            Self::Text(text) => visitor.visit_str(text),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option
        unit unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

impl IntoDeserializer<'_, Unread> for Leaf<'_> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

/// Makes a range of numbers. Bevy gives a range no way to read itself.
pub(super) fn make_range(
    registry: &TypeRegistry,
    wanted: TypeId,
    from: &Value<'_>,
    to: &Value<'_>,
    with_end: bool,
) -> Option<Box<dyn PartialReflect>> {
    macro_rules! first_of {
        ($($number:ty),*) => {
            None$(.or_else(|| range_of::<$number>(registry, wanted, from, to, with_end)))*
        };
    }
    first_of!(
        f32, f64, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
    )
}

fn range_of<T: Clone + Reflect + Send + Sync + TypePath>(
    registry: &TypeRegistry,
    wanted: TypeId,
    from: &Value<'_>,
    to: &Value<'_>,
    with_end: bool,
) -> Option<Box<dyn PartialReflect>> {
    let kind = if with_end {
        TypeId::of::<RangeInclusive<T>>()
    } else {
        TypeId::of::<Range<T>>()
    };
    if kind != wanted {
        return None;
    }
    let number = |value| {
        let made = make(registry.get(TypeId::of::<T>())?, value)?;
        made.try_downcast_ref::<T>().cloned()
    };
    let (from, to) = (number(from)?, number(to)?);
    Some(if with_end {
        Box::new(from..=to)
    } else {
        Box::new(from..to)
    })
}
