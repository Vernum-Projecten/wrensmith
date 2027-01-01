// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a type is.

use std::any::TypeId;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::ops::{Range, RangeInclusive};
use std::path::PathBuf;
use std::time::Duration;

use bevy::asset::ReflectHandle;
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::world::World;
use bevy::reflect::enums::VariantInfo;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{NamedField, TypeInfo, TypeRegistration, TypeRegistry, UnnamedField};
use wrensmith_link::message::{
    self, ChoiceInfo, DescribeTypes, DescribedTypes, FieldInfo, SceneText, ValueKind, ValueNow,
};
use wrensmith_loader::values::{Files, inner_of_option};

use super::Teller;
use super::limits::{limits, of_type, whole};
use crate::scene;

/// The most types that one question may name.
const MOST_ASKED: usize = 1000;

/// The most types in an answer, with those that are left to ask. All of Bevy has fewer.
const MOST_TYPES: usize = 10_000;

/// The most bytes of all types in one answer. A message can hold twice that.
const MOST_BYTES: usize = 8 * 1024 * 1024;

/// What a type, a field or a value counts without its texts.
const BYTES_OF_ONE: usize = 64;

/// Describes some types, and every type inside them.
pub(crate) fn describe(world: &World, question: &DescribeTypes) -> DescribedTypes {
    describe_at_most(world, question, MOST_BYTES)
}

pub(super) fn describe_at_most(
    world: &World,
    question: &DescribeTypes,
    most: usize,
) -> DescribedTypes {
    let registry = world.resource::<AppTypeRegistry>().read();
    let files = scene::files_now(world).only_names();
    let asked = question.types.iter().take(MOST_ASKED);
    let asked = asked.filter_map(|name| registry.get_with_type_path(name.as_str()));
    let mut waiting: VecDeque<TypeId> = asked.map(TypeRegistration::type_id).collect();
    let mut seen = HashSet::new();
    let mut found = BTreeMap::new();
    let mut left = BTreeSet::new();
    let mut room = most;
    while let Some(next) = waiting.pop_front() {
        if seen.len() == MOST_TYPES || !seen.insert(next) {
            continue;
        }
        // Bevy does not have to know the type of a field.
        let Some(kind) = registry.get(next) else {
            continue;
        };
        let name = kind.type_info().type_path();
        if room == 0 {
            left.insert(name);
            continue;
        }
        let mut inside = Vec::new();
        let one = describe_one(&registry, &files, kind, &mut inside);
        // The first one always fits, so that each question brings the app further.
        match room.checked_sub(size(&one)) {
            None if !found.is_empty() => {
                room = 0;
                left.insert(name);
                continue;
            }
            rest => room = rest.unwrap_or_default(),
        }
        waiting.extend(inside);
        found.insert(name, one);
    }
    let mut described = DescribedTypes::default();
    described.types = found.into_values().collect();
    described.left = left.into_iter().map(Into::into).collect();
    described
}

/// Counts about what a type takes in a message.
fn size(one: &message::TypeInfo) -> usize {
    let text = |text: &Option<SceneText>| text.as_ref().map_or(0, |text| text.as_str().len());
    let fields = |fields: &[FieldInfo]| -> usize {
        let sizes = fields.iter().map(|field| {
            BYTES_OF_ONE + text(&field.name) + field.of.as_str().len() + text(&field.help)
        });
        sizes.sum()
    };
    let kind = match &one.kind {
        ValueKind::Fields { fields: all } => fields(all),
        ValueKind::Choices { choices } => {
            let sizes = choices.iter().map(|choice| {
                let name = choice.name.as_str().len();
                BYTES_OF_ONE + name + text(&choice.help) + fields(&choice.fields)
            });
            sizes.sum()
        }
        _ => BYTES_OF_ONE,
    };
    let start = one.start.as_ref().map_or(0, size_of_value);
    BYTES_OF_ONE + one.name.as_str().len() + text(&one.help) + kind + start
}

fn size_of_value(value: &ValueNow) -> usize {
    let inside = match value {
        ValueNow::One(text) | ValueNow::Locked { text, .. } => text.as_str().len(),
        ValueNow::Fields(values) => values.iter().map(size_of_value).sum(),
        ValueNow::Choice { name, values } => {
            let values: usize = values.iter().map(size_of_value).sum();
            name.as_str().len() + values
        }
        _ => 0,
    };
    BYTES_OF_ONE + inside
}

fn describe_one(
    registry: &TypeRegistry,
    files: &Files,
    kind: &TypeRegistration,
    inside: &mut Vec<TypeId>,
) -> message::TypeInfo {
    let start = kind.data::<ReflectDefault>().map(ReflectDefault::default);
    let nobody = |_| None;
    let mut teller = Teller::new(registry, files, &nobody);
    message::TypeInfo {
        name: kind.type_info().type_path().into(),
        kind: kind_of(registry, kind, inside),
        start: start.map(|start| teller.tell(start.as_partial_reflect())),
        help: help(kind.type_info().docs()),
    }
}

/// Says what the values of a type look like, and notes the types inside it.
fn kind_of(
    registry: &TypeRegistry,
    kind: &TypeRegistration,
    inside: &mut Vec<TypeId>,
) -> ValueKind {
    if let Some(handle) = kind.data::<ReflectHandle>() {
        let of = registry.get_type_info(handle.asset_type_id());
        return ValueKind::File {
            of: of.map(|of| of.type_path().into()),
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
                help: help(choice.docs()),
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
            limits: limits(field.custom_attributes(), field.type_id()),
            help: help(field.docs()),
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
            limits: limits(field.custom_attributes(), field.type_id()),
            help: help(field.docs()),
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
    if let Some(found) = whole(kind) {
        return Some(ValueKind::Whole(of_type(found)));
    }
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

/// Takes what stands above something in the code. Each line of it begins with the space behind `///`.
fn help(words: Option<&str>) -> Option<SceneText> {
    let lines = words?.trim().lines();
    let lines: Vec<&str> = lines
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect();
    Some(lines.join("\n").into())
}
