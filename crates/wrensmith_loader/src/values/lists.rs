// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lists of values (ADR 0062).
//!
//! Bevy has no form for one in a file. So a list stands there as a type of this library, `wrensmith_loader::List`, with
//! a value for each row. A row that maps one value to another one is a `wrensmith_loader::Pair`.

use bevy::reflect::array::DynamicArray;
use bevy::reflect::list::DynamicList;
use bevy::reflect::map::DynamicMap;
use bevy::reflect::set::DynamicSet;
use bevy::reflect::{
    PartialReflect, ReflectMut, ReflectOwned, ReflectRef, TypeInfo, TypeRegistration, TypeRegistry,
};
use wrensmith_bsn::{LIST, PAIR, Value};

use super::files::Files;
use super::write::{write_into, write_listed};
use super::{Maker, Misfit, check_count, misfit, whole};

/// Whether a type has rows, and a file says all of them or none.
pub(super) fn is_list(kind: &TypeRegistration) -> bool {
    matches!(
        kind.type_info(),
        TypeInfo::List(_) | TypeInfo::Array(_) | TypeInfo::Map(_) | TypeInfo::Set(_)
    )
}

impl Maker<'_> {
    /// Makes a list. A row that does not fit is noted and left out.
    pub(super) fn make_list(
        &mut self,
        kind: &TypeRegistration,
        value: &Value<'_>,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let rows = value.rows().ok_or_else(|| misfit(value.text, kind))?;
        let info = kind.type_info();
        match info {
            TypeInfo::List(list) => {
                let mut made = DynamicList::default();
                self.each_row(rows, |maker, row| {
                    made.push_box(maker.make_value(list.item_ty().id(), row)?);
                    Ok(())
                });
                made.set_represented_type(Some(info));
                Ok(Box::new(made))
            }
            TypeInfo::Array(array) => {
                // All of them have to be there, so one that does not fit takes the others along.
                let wanted = array.capacity();
                check_count(rows.len(), wanted)?;
                if rows.len() < wanted {
                    let there = rows.len();
                    return Err(format!(
                        "it has {there} values, and the type needs {wanted}"
                    ));
                }
                let made = rows
                    .iter()
                    .map(|row| self.make_value(array.item_ty().id(), &row.value));
                let mut made: DynamicArray =
                    made.collect::<Result<Vec<_>, _>>()?.into_iter().collect();
                made.set_represented_type(Some(info));
                Ok(Box::new(made))
            }
            TypeInfo::Set(set) => {
                // The type itself compares its values. One that only looks like it cannot do that for each of them.
                let mut made = whole(kind, &DynamicSet::default())?;
                self.each_row(rows, |maker, row| {
                    let value = maker.make_value(set.value_ty().id(), row)?;
                    if let ReflectMut::Set(made) = made.reflect_mut() {
                        made.insert_boxed(value);
                    }
                    Ok(())
                });
                Ok(made)
            }
            TypeInfo::Map(map) => {
                let mut made = whole(kind, &DynamicMap::default())?;
                self.each_row(rows, |maker, row| {
                    let pair = row
                        .pair()
                        .ok_or_else(|| format!("here stands a pair, such as `{PAIR}(\"a\", 1)`"))?;
                    let key = maker.make_value(map.key_ty().id(), &pair.0.value)?;
                    let value = maker.make_value(map.value_ty().id(), &pair.1.value)?;
                    if let ReflectMut::Map(made) = made.reflect_mut()
                        && made.insert_boxed(key, value).is_some()
                    {
                        let key = pair.0.value.text;
                        return Err(format!("`{key}` is there twice, and the last one counts"));
                    }
                    Ok(())
                });
                Ok(made)
            }
            _ => Err(misfit(value.text, kind)),
        }
    }

    fn each_row(
        &mut self,
        rows: &[wrensmith_bsn::ListedValue<'_>],
        mut take: impl FnMut(&mut Self, &Value<'_>) -> Result<(), Misfit>,
    ) {
        for (at, row) in rows.iter().enumerate() {
            self.way.push(at.to_string());
            if let Err(misfit) = take(self, &row.value) {
                self.note(&misfit);
            }
            self.way.pop();
        }
    }
}

/// Puts a value in the place of another one of the same type.
///
/// Bevy's `apply` is not enough, because it keeps the rows of a longer list.
pub(super) fn put(
    target: &mut dyn PartialReflect,
    made: Box<dyn PartialReflect>,
) -> Result<(), Misfit> {
    let other = || "the value has another type".to_owned();
    let made = match made.try_into_reflect() {
        Ok(made) => {
            let target = target.try_as_reflect_mut().ok_or_else(other)?;
            return target.set(made).map_err(|_made| other());
        }
        Err(made) => made,
    };
    // Bevy cannot make each of these from one that only looks like it, such as the layers of a camera.
    match (target.reflect_mut(), made.reflect_owned()) {
        (ReflectMut::List(target), ReflectOwned::List(mut made)) => {
            target.drain();
            for row in made.drain() {
                target.push(row);
            }
            Ok(())
        }
        (ReflectMut::Array(target), ReflectOwned::Array(made)) => {
            let mut rows = made.drain().into_iter().enumerate();
            rows.try_for_each(|(at, row)| put(target.get_mut(at).ok_or_else(other)?, row))
        }
        (ReflectMut::Tuple(target), ReflectOwned::Tuple(made)) => {
            let mut rows = made.drain().into_iter().enumerate();
            rows.try_for_each(|(at, row)| put(target.field_mut(at).ok_or_else(other)?, row))
        }
        _ => Err(other()),
    }
}

/// Writes a list with all of its rows. Returns nothing when it has none or one of them has no text.
pub(super) fn write_list(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn PartialReflect,
    out: &mut String,
) -> Option<()> {
    let row = |value: &dyn PartialReflect| {
        let mut out = String::new();
        write_row(registry, files, value, &mut out)?;
        Some(out)
    };
    let rows: Vec<String> = match value.reflect_ref() {
        ReflectRef::List(list) => list.iter().map(row).collect::<Option<_>>()?,
        ReflectRef::Array(array) => array.iter().map(row).collect::<Option<_>>()?,
        ReflectRef::Set(set) => in_order(set.iter().map(row).collect::<Option<_>>()?),
        ReflectRef::Map(map) => {
            let rows = map.iter().map(|(key, value)| {
                let (key, value) = (row(key)?, row(value)?);
                Some(format!("{PAIR}({key}, {value})"))
            });
            in_order(rows.collect::<Option<_>>()?)
        }
        _ => return None,
    };
    out.push_str(LIST);
    out.push('(');
    out.push_str(&rows.join(", "));
    out.push(')');
    Some(())
}

/// Most of these types have another order in each run, and a file would change without an edit.
fn in_order(mut rows: Vec<String>) -> Vec<String> {
    rows.sort_unstable();
    rows
}

/// Writes one row. Bevy reads no `(a, b)` in a file.
fn write_row(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn PartialReflect,
    out: &mut String,
) -> Option<()> {
    if let ReflectRef::Tuple(pair) = value.reflect_ref()
        && pair.field_len() == 2
    {
        out.push_str(PAIR);
        return write_listed(registry, files, pair.iter_fields().map(Some), out);
    }
    write_into(registry, files, value, out)
}
