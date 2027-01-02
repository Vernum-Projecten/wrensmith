// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a type is.

use std::any::TypeId;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Debug;
use std::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroIsize, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroUsize,
};
use std::ops::{Range, RangeInclusive};
use std::path::PathBuf;
use std::time::Duration;

use bevy::asset::ReflectHandle;
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::world::World;
use bevy::reflect::attributes::CustomAttributes;
use bevy::reflect::enums::VariantInfo;
use bevy::reflect::{
    GenericInfo, NamedField, TypeInfo, TypeRegistration, TypeRegistry, UnnamedField,
};
use wrensmith_link::message::{
    self, ChoiceInfo, DescribeTypes, DescribedTypes, FieldInfo, SceneText, ValueKind, ValueLimits,
};
use wrensmith_loader::values::{Files, default_of, inner_of_option};

use super::Teller;
use crate::{scene, start};

/// Takes what stands above something in the code. Bevy keeps it only with a feature that a game does not have to have, and
/// without it there is not even a function for it.
macro_rules! help {
    ($of:expr) => {{
        #[cfg(feature = "own")]
        let help = $of.docs().map(without_first_space);
        #[cfg(not(feature = "own"))]
        let help = None;
        help
    }};
}

/// The most types that one question may name.
const MOST_ASKED: usize = 1000;

/// The most types in an answer. All of Bevy has fewer.
const MOST_TYPES: usize = 10_000;

/// Describes some types, and every type inside them.
pub(crate) fn describe(world: &World, question: &DescribeTypes) -> DescribedTypes {
    let registry = world.resource::<AppTypeRegistry>().read();
    let files = scene::files_now(world).only_names();
    let asked = question.types.iter().take(MOST_ASKED);
    let asked = asked.filter_map(|name| registry.get_with_type_path(name.as_str()));
    let mut waiting: Vec<TypeId> = asked.map(TypeRegistration::type_id).collect();
    let mut seen = HashSet::new();
    let mut found = BTreeMap::new();
    while let Some(next) = waiting.pop() {
        if seen.len() == MOST_TYPES || !seen.insert(next) {
            continue;
        }
        // Bevy does not have to know the type of a field.
        let Some(kind) = registry.get(next) else {
            continue;
        };
        let name = kind.type_info().type_path();
        found.insert(name, describe_one(&registry, &files, kind, &mut waiting));
    }
    let mut described = DescribedTypes::default();
    described.types = found.into_values().collect();
    described
}

fn describe_one(
    registry: &TypeRegistry,
    files: &Files,
    kind: &TypeRegistration,
    inside: &mut Vec<TypeId>,
) -> message::TypeInfo {
    // A type of a game has code of its own for making, telling and dropping its start value.
    let start = start::survive(|| {
        let start = default_of(kind)?;
        let nobody = |_| None;
        let told = Teller::new(registry, files, &nobody).tell(start.as_partial_reflect());
        drop(start);
        Some(told)
    });
    message::TypeInfo {
        name: kind.type_info().type_path().into(),
        kind: kind_of(registry, kind, inside),
        start: start.flatten(),
        help: help!(kind.type_info()),
    }
}

/// Says what the values of a type look like, and notes the types inside it.
fn kind_of(
    registry: &TypeRegistry,
    kind: &TypeRegistration,
    inside: &mut Vec<TypeId>,
) -> ValueKind {
    if kind.data::<ReflectHandle>().is_some() {
        // Most kinds of files are not in the list of types, and the type of the handle names them all the same.
        let inside = kind.type_info().generics().iter();
        let of = inside.filter_map(|one| match one {
            GenericInfo::Type(of) => Some(of.type_path().into()),
            GenericInfo::Const(_) => None,
        });
        return ValueKind::File {
            of: of.take(1).next(),
        };
    }
    if let Some(found) = one_value(kind.type_id()) {
        return found;
    }
    if kind.type_info().type_path() == "smol_str::SmolStr" {
        // The name of a font. Bevy does not hand its type on.
        return ValueKind::Text;
    }
    if let Some(of) = inner_of_option(kind) {
        inside.push(of);
        let of = registry.get_type_info(of);
        return of.map_or(ValueKind::Other, |of| ValueKind::Optional {
            of: of.type_path().into(),
        });
    }
    match kind.type_info() {
        TypeInfo::Struct(info) => ValueKind::Fields {
            fields: named(info.iter(), inside),
        },
        TypeInfo::TupleStruct(info) => ValueKind::Fields {
            fields: unnamed(info.iter(), inside),
        },
        TypeInfo::Tuple(info) => ValueKind::Fields {
            fields: unnamed(info.iter(), inside),
        },
        TypeInfo::Enum(info) => {
            let choices = info.iter().map(|choice| ChoiceInfo {
                name: choice.name().into(),
                help: help!(choice),
                fields: match choice {
                    VariantInfo::Struct(choice) => named(choice.iter(), inside),
                    VariantInfo::Tuple(choice) => unnamed(choice.iter(), inside),
                    VariantInfo::Unit(_) => Vec::new(),
                },
            });
            ValueKind::Choices {
                choices: choices.collect(),
            }
        }
        TypeInfo::List(info) => list(info.item_ty().id(), info.item_ty().path(), inside),
        TypeInfo::Array(info) => list(info.item_ty().id(), info.item_ty().path(), inside),
        TypeInfo::Set(info) => list(info.value_ty().id(), info.value_ty().path(), inside),
        TypeInfo::Map(info) => {
            let (name, value) = (info.key_ty(), info.value_ty());
            inside.extend([name.id(), value.id()]);
            ValueKind::Pairs {
                name: name.path().into(),
                value: value.path().into(),
            }
        }
        TypeInfo::Opaque(_) => ValueKind::Other,
    }
}

fn named<'f>(
    fields: impl Iterator<Item = &'f NamedField>,
    inside: &mut Vec<TypeId>,
) -> Vec<FieldInfo> {
    let fields = fields.map(|field| {
        inside.push(field.type_id());
        FieldInfo {
            name: Some(field.name().into()),
            of: field.type_path().into(),
            limits: limits(field.custom_attributes()),
            help: help!(field),
        }
    });
    fields.collect()
}

fn unnamed<'f>(
    fields: impl Iterator<Item = &'f UnnamedField>,
    inside: &mut Vec<TypeId>,
) -> Vec<FieldInfo> {
    let fields = fields.map(|field| {
        inside.push(field.type_id());
        FieldInfo {
            name: None,
            of: field.type_path().into(),
            limits: limits(field.custom_attributes()),
            help: help!(field),
        }
    });
    fields.collect()
}

fn list(of: TypeId, name: &str, inside: &mut Vec<TypeId>) -> ValueKind {
    inside.push(of);
    ValueKind::List { of: name.into() }
}

/// Says what a type is that has no others inside it.
fn one_value(kind: TypeId) -> Option<ValueKind> {
    macro_rules! whole_numbers {
        ($($number:ty),*) => {
            $(
                if kind == TypeId::of::<$number>() {
                    return Some(ValueKind::Whole(ValueLimits {
                        least: Some(text(<$number>::MIN)),
                        most: Some(text(<$number>::MAX)),
                        below: None,
                    }));
                }
            )*
        };
    }
    whole_numbers!(
        i8,
        i16,
        i32,
        i64,
        i128,
        isize,
        u8,
        u16,
        u32,
        u64,
        u128,
        usize,
        NonZeroI8,
        NonZeroI16,
        NonZeroI32,
        NonZeroI64,
        NonZeroIsize,
        NonZeroU8,
        NonZeroU16,
        NonZeroU32,
        NonZeroU64,
        NonZeroUsize
    );
    macro_rules! ranges {
        ($($number:ty),*) => {
            $(
                let with_end = kind == TypeId::of::<RangeInclusive<$number>>();
                if with_end || kind == TypeId::of::<Range<$number>>() {
                    let of = stringify!($number).into();
                    return Some(ValueKind::Range { of, with_end });
                }
            )*
        };
    }
    ranges!(
        f32, f64, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
    );
    let is = |one: TypeId| one == kind;
    Some(if is(TypeId::of::<bool>()) {
        ValueKind::YesNo
    } else if is(TypeId::of::<f32>()) || is(TypeId::of::<f64>()) {
        ValueKind::Fraction
    } else if is(TypeId::of::<char>()) {
        ValueKind::Letter
    } else if is(TypeId::of::<String>())
        || is(TypeId::of::<Cow<'static, str>>())
        || is(TypeId::of::<PathBuf>())
    {
        ValueKind::Text
    } else if is(TypeId::of::<Duration>()) {
        ValueKind::Time
    } else if is(TypeId::of::<Entity>()) {
        ValueKind::Thing
    } else {
        return None;
    })
}

/// Reads the limits that stand at a field. Rust takes `@0.0..=1.0` for a range of `f64`, whatever the field is, so
/// every kind of number counts. Nobody checks what a game writes there, so only ends that are in order go on.
fn limits(notes: &CustomAttributes) -> ValueLimits {
    macro_rules! of_numbers {
        ($($number:ty),*) => {
            $(
                if let Some(range) = notes.get::<RangeInclusive<$number>>() {
                    return in_order(range.start(), range.end(), false);
                }
                if let Some(range) = notes.get::<Range<$number>>() {
                    return in_order(&range.start, &range.end, true);
                }
            )*
        };
    }
    of_numbers!(
        f32, f64, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
    );
    ValueLimits::default()
}

fn in_order<T: PartialOrd + Debug>(least: &T, end: &T, is_below: bool) -> ValueLimits {
    let (from, to) = (format!("{least:?}"), format!("{end:?}"));
    let is_finite = |text: &str| text.parse::<f64>().is_ok_and(f64::is_finite);
    let fits = if is_below { least < end } else { least <= end };
    if !(fits && is_finite(&from) && is_finite(&to)) {
        return ValueLimits::default();
    }
    let (most, below) = if is_below {
        (None, Some(to.into()))
    } else {
        (Some(to.into()), None)
    };
    ValueLimits {
        least: Some(from.into()),
        most,
        below,
    }
}

/// Each line of a comment in the code begins with the space behind `///`.
#[cfg(feature = "own")]
fn without_first_space(words: &str) -> SceneText {
    let lines = words.trim().lines();
    let lines: Vec<&str> = lines
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect();
    lines.join("\n").into()
}

fn text(number: impl ToString) -> SceneText {
    number.to_string().into()
}
