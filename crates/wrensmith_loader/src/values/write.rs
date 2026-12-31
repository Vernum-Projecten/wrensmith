// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From a value of Bevy to the text of a scene.

use std::fmt::Write as _;
use std::ops::{Range, RangeInclusive};

use bevy::asset::ReflectHandle;
use bevy::reflect::enums::{Enum, VariantType};
use bevy::reflect::{PartialReflect, ReflectRef, TypeRegistry};
use wrensmith_bsn::{is_name, quote};

use super::files::Files;

/// Writes a value whole, with the name of each type. Returns nothing for one that a scene file
/// cannot hold, such as a list.
pub fn write(registry: &TypeRegistry, files: &Files, value: &dyn PartialReflect) -> Option<String> {
    let mut out = String::new();
    write_into(registry, files, value, &mut out)?;
    Some(out)
}

fn write_into(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn PartialReflect,
    out: &mut String,
) -> Option<()> {
    let info = value.get_represented_type_info()?;
    if let Some(handle) = registry.get_type_data::<ReflectHandle>(info.type_id()) {
        let handle = handle.downcast_handle_untyped(value.try_as_reflect()?.as_any())?;
        let path = handle.path().map(|path| files.as_written(path).to_string());
        out.push_str(&quote(&path.unwrap_or_default()));
        return Some(());
    }
    match value.reflect_ref() {
        ReflectRef::Struct(value) => {
            out.push_str(info.type_path());
            let fields = (0..value.field_len()).map(|at| (value.name_at(at), value.field_at(at)));
            write_named(registry, files, fields, out)
        }
        ReflectRef::TupleStruct(value) => {
            out.push_str(info.type_path());
            let fields = (0..value.field_len()).map(|at| value.field(at));
            write_listed(registry, files, fields, out)
        }
        ReflectRef::Tuple(value) => {
            let fields = (0..value.field_len()).map(|at| value.field(at));
            write_listed(registry, files, fields, out)
        }
        ReflectRef::Enum(value) => write_choice(registry, files, value, info.type_path(), out),
        ReflectRef::Opaque(value) => write_leaf(value, out),
        _ => None,
    }
}

fn write_choice(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn Enum,
    owner: &str,
    out: &mut String,
) -> Option<()> {
    // Everybody knows these two without the name of their type.
    if !owner.starts_with("core::option::Option<") {
        out.push_str(owner);
        out.push_str("::");
    }
    out.push_str(value.variant_name());
    match value.variant_type() {
        VariantType::Unit => Some(()),
        VariantType::Struct => {
            let fields = (0..value.field_len()).map(|at| (value.name_at(at), value.field_at(at)));
            write_named(registry, files, fields, out)
        }
        VariantType::Tuple => {
            let fields = (0..value.field_len()).map(|at| value.field_at(at));
            write_listed(registry, files, fields, out)
        }
    }
}

fn write_named<'v>(
    registry: &TypeRegistry,
    files: &Files,
    fields: impl Iterator<Item = (Option<&'v str>, Option<&'v dyn PartialReflect>)>,
    out: &mut String,
) -> Option<()> {
    out.push_str(" { ");
    for (at, (name, value)) in fields.enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        out.push_str(name.filter(|name| is_name(name))?);
        out.push_str(": ");
        write_into(registry, files, value?, out)?;
    }
    out.push_str(" }");
    Some(())
}

fn write_listed<'v>(
    registry: &TypeRegistry,
    files: &Files,
    fields: impl Iterator<Item = Option<&'v dyn PartialReflect>>,
    out: &mut String,
) -> Option<()> {
    out.push('(');
    for (at, value) in fields.enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        write_into(registry, files, value?, out)?;
    }
    out.push(')');
    Some(())
}

fn write_leaf(value: &dyn PartialReflect, out: &mut String) -> Option<()> {
    if let Some(text) = value.try_downcast_ref::<String>() {
        out.push_str(&quote(text));
        return Some(());
    }
    if let Some(letter) = value.try_downcast_ref::<char>() {
        return write!(out, "{letter:?}").ok();
    }
    if let Some(number) = value.try_downcast_ref::<f32>() {
        return number.is_finite().then(|| write!(out, "{number:?}").ok())?;
    }
    if let Some(number) = value.try_downcast_ref::<f64>() {
        return number.is_finite().then(|| write!(out, "{number:?}").ok())?;
    }
    macro_rules! whole_numbers {
        ($($number:ty),*) => {
            $(
                if let Some(number) = value.try_downcast_ref::<$number>() {
                    return write!(out, "{number}").ok();
                }
            )*
        };
    }
    whole_numbers!(
        bool, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, usize
    );
    macro_rules! ranges {
        ($($number:ty),*) => {
            $(
                if let Some(range) = value.try_downcast_ref::<Range<$number>>() {
                    return write!(out, "{:?}..{:?}", range.start, range.end).ok();
                }
                if let Some(range) = value.try_downcast_ref::<RangeInclusive<$number>>() {
                    return write!(out, "{:?}..={:?}", range.start(), range.end()).ok();
                }
            )*
        };
    }
    ranges!(f32, f64, i32, i64, u32, u64, usize);
    None
}
