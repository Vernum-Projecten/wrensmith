// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From a value of Bevy to the text of a scene.

use std::fmt::{self, Write as _};
use std::ops::{Range, RangeInclusive};
use std::time::Duration;

use bevy::asset::ReflectHandle;
use bevy::ecs::entity::Entity;
use bevy::reflect::enums::{Enum, VariantType};
use bevy::reflect::{
    PartialReflect, Reflect, ReflectRef, ReflectSerialize, TypePath as _, TypeRegistry,
};
use serde::Serialize as _;
use wrensmith_bsn::{Limits, is_name, quote, read_value};

use super::Maker;
use super::files::Files;
use super::leaf;
use super::lists::write_list;

/// Writes a value whole, with the name of each type. Returns nothing for one that a scene file
/// cannot hold, such as the number of an entity, and for one that nobody could read again.
pub fn write(registry: &TypeRegistry, files: &Files, value: &dyn PartialReflect) -> Option<String> {
    let mut out = String::new();
    write_into(registry, files, value, &mut out)?;
    // One value alone is right when it is written.
    (!out.contains(['(', '{']) || reads_back(registry, files, value, &out)).then_some(out)
}

fn reads_back(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn PartialReflect,
    text: &str,
) -> bool {
    let Ok(read) = read_value(text, Limits::default()) else {
        return false;
    };
    // Nothing is loaded for this, and a thing is never in such a text.
    let (files, nobody) = (files.only_names(), |_: &str| None);
    let mut maker = Maker::new(registry, &files, &nobody);
    // A game puts it over the value that is there. Not each of these types can be made from nothing.
    let is_read = match value.reflect_clone() {
        Ok(mut there) => maker
            .write_value(there.as_partial_reflect_mut(), &read)
            .is_ok(),
        Err(_no_copy) => value
            .get_represented_type_info()
            .is_some_and(|info| maker.make_value(info.type_id(), &read).is_ok()),
    };
    is_read && maker.misfits.is_empty()
}

pub(super) fn write_into(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn PartialReflect,
    out: &mut String,
) -> Option<()> {
    if value.try_downcast_ref::<Entity>().is_some() {
        // Its number means something in this run only. A file names a thing with `#`.
        return None;
    }
    let info = value.get_represented_type_info()?;
    if let Some(handle) = registry.get_type_data::<ReflectHandle>(info.type_id()) {
        let handle = handle.downcast_handle_untyped(value.try_as_reflect()?.as_any())?;
        let path = files.path_of(&handle);
        let path = path.map(|path| files.as_written(&path).to_string());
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
        ReflectRef::Opaque(value) => write_leaf(registry, value, out),
        _ => write_list(registry, files, value, out),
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

fn write_leaf(registry: &TypeRegistry, value: &dyn PartialReflect, out: &mut String) -> Option<()> {
    if let Some(text) = value.try_downcast_ref::<String>() {
        out.push_str(&quote(text));
        return Some(());
    }
    if let Some(time) = value.try_downcast_ref::<Duration>() {
        let (seconds, rest) = (time.as_secs(), time.subsec_nanos());
        let name = Duration::type_path();
        return write!(out, "{name} {{ secs: {seconds}, nanos: {rest} }}").ok();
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
    ranges!(
        f32, f64, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
    );
    write_as_its_type_does(registry, value, out)
}

/// Writes a value the way its type does for a file, when it is one text or one number and reads the same again.
fn write_as_its_type_does(
    registry: &TypeRegistry,
    value: &dyn PartialReflect,
    out: &mut String,
) -> Option<()> {
    struct AsText<'v>(&'v ReflectSerialize, &'v dyn Reflect);

    impl fmt::Display for AsText<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            (*self.0.get_serializable(self.1)).serialize(f)
        }
    }

    let value = value.try_as_reflect()?;
    let kind = registry.get(value.as_any().type_id())?;
    let mut text = String::new();
    // An error says that the type is more than one value.
    write!(text, "{}", AsText(kind.data()?, value)).ok()?;
    let forms = [quote(&text), text].into_iter();
    let mut same = forms.filter(|form| {
        let read = read_value(form, Limits::default()).ok();
        let made = read.and_then(|read| leaf::make(kind, &read));
        made.is_some_and(|made| made.reflect_partial_eq(value) == Some(true))
    });
    out.push_str(&same.next()?);
    Some(())
}
