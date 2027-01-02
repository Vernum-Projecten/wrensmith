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
use wrensmith_bsn::{LIST, Limits, ListedValue, NotYet, PAIR, Value, not_yet};

use super::files::Files;
use super::write::write_into;
use super::{Maker, Misfit, check_count, misfit, whole};

/// Whether a type has rows, and a file says all of them or none.
pub(super) fn is_list(kind: &TypeRegistration) -> bool {
    matches!(
        kind.type_info(),
        TypeInfo::List(_) | TypeInfo::Array(_) | TypeInfo::Map(_) | TypeInfo::Set(_)
    )
}

/// Returns the values of a tuple in the form of a file: a pair, or a list for any other number.
pub(super) fn tuple_values<'t>(value: &Value<'t>, count: usize) -> Option<Vec<ListedValue<'t>>> {
    if count == 2 {
        let (first, second) = value.pair()?;
        Some(vec![first.clone(), second.clone()])
    } else {
        value.rows().map(<[_]>::to_vec)
    }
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
        rows: &[ListedValue<'_>],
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

/// Writes a list with all of its rows. Returns nothing when one of them has no text, or when Bevy's reader would refuse
/// the file for it.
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
        ReflectRef::Set(set) => in_order(value, set.iter().map(row).collect::<Option<_>>()?),
        ReflectRef::Map(map) => {
            let rows = map.iter().map(|(key, value)| {
                let (key, value) = (row(key)?, row(value)?);
                Some(format!("{PAIR}({key}, {value})"))
            });
            in_order(value, rows.collect::<Option<_>>()?)
        }
        _ => return None,
    };
    let list = format!("{LIST}({})", rows.join(", "));
    is_for_bevy(&list).then(|| out.push_str(&list))
}

/// Whether Bevy's reader takes a list. For the four here it has a repair that is not merged yet, and they are in nearly
/// every scene.
fn is_for_bevy(list: &str) -> bool {
    use NotYet::{Exponent, HexEscape, NameLikeBool, NegativeNumber};
    let waits = |it: &NotYet| matches!(it, NegativeNumber | Exponent | NameLikeBool | HexEscape);
    not_yet(list, Limits::default()).is_ok_and(|all| all.keys().all(waits))
}

/// Gives the rows an order when their type has another one in each run, because a file would change without an edit.
fn in_order(of: &dyn PartialReflect, mut rows: Vec<String>) -> Vec<String> {
    if has_no_order(of.reflect_short_type_path()) {
        rows.sort_unstable();
    }
    rows
}

pub(super) fn has_no_order(name: &str) -> bool {
    let name = name.split('<').next().unwrap_or(name);
    name.ends_with("HashMap") || name.ends_with("HashSet")
}

/// Writes one row. Bevy reads no `(a, b)` in a file.
fn write_row(
    registry: &TypeRegistry,
    files: &Files,
    value: &dyn PartialReflect,
    out: &mut String,
) -> Option<()> {
    let ReflectRef::Tuple(tuple) = value.reflect_ref() else {
        return write_into(registry, files, value, out);
    };
    out.push_str(if tuple.field_len() == 2 { PAIR } else { LIST });
    out.push('(');
    for (at, value) in tuple.iter_fields().enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        write_row(registry, files, value, out)?;
    }
    out.push(')');
    Some(())
}
