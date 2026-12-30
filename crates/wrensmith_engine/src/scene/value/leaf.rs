// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The values that have no others inside them.

use std::any::TypeId;
use std::ops::{Range, RangeInclusive};

use bevy::reflect::{
    PartialReflect, Reflect, ReflectDeserialize, TypePath, TypeRegistration, TypeRegistry,
};
use serde::de::value::{BoolDeserializer, CharDeserializer, F64Deserializer, StrDeserializer};
use serde::de::value::{I64Deserializer, I128Deserializer, U64Deserializer};
use wrensmith_bsn::{Value, ValueKind};

/// What the reader of a type answers. Nobody sees its text, because ours names the value.
type Unread = serde::de::value::Error;

/// Makes a number, a text or something else that Bevy reads as one value.
///
/// The type reads it itself, so a number that is too large for it is refused.
pub(super) fn make(kind: &TypeRegistration, value: &Value<'_>) -> Option<Box<dyn PartialReflect>> {
    let reads = kind.data::<ReflectDeserialize>()?;
    let made: Result<Box<dyn Reflect>, Unread> = match &value.kind {
        ValueKind::Int(number) => {
            if let Ok(number) = u64::try_from(*number) {
                reads.deserialize(U64Deserializer::new(number))
            } else if let Ok(number) = i64::try_from(*number) {
                reads.deserialize(I64Deserializer::new(number))
            } else {
                reads.deserialize(I128Deserializer::new(*number))
            }
        }
        ValueKind::Float(number) => reads.deserialize(F64Deserializer::new(*number)),
        ValueKind::Bool(is_on) => reads.deserialize(BoolDeserializer::new(*is_on)),
        ValueKind::Letter(letter) => reads.deserialize(CharDeserializer::new(*letter)),
        ValueKind::Text(text) => reads.deserialize(StrDeserializer::new(text)),
        _ => return None,
    };
    // NOTE: our own design; the text of `serde` names no place in the scene, and the caller has
    // the value and the type for a better one.
    Some(made.ok()?.into_partial_reflect())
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
