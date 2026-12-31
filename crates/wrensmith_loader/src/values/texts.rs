// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_bsn::{Fields, Value, ValueKind};

/// Goes through the texts in some values. Some of them are the paths of files.
pub fn texts_in<'v>(fields: &'v Fields<'_>) -> impl Iterator<Item = &'v str> {
    let mut waiting: Vec<&Value<'_>> = values_in(fields).collect();
    std::iter::from_fn(move || {
        while let Some(value) = waiting.pop() {
            match &value.kind {
                ValueKind::Text(text) => return Some(&**text),
                ValueKind::Type { fields, .. } => waiting.extend(values_in(fields)),
                ValueKind::Tuple { values, .. } => {
                    waiting.extend(values.iter().map(|listed| &listed.value));
                }
                _ => {}
            }
        }
        None
    })
}

fn values_in<'v, 't>(fields: &'v Fields<'t>) -> impl Iterator<Item = &'v Value<'t>> + use<'v, 't> {
    let (named, listed) = match fields {
        Fields::None => (None, None),
        Fields::Named { values, .. } => (Some(values), None),
        Fields::Listed { values, .. } => (None, Some(values)),
    };
    let named = named.into_iter().flatten().map(|named| &named.value);
    named.chain(listed.into_iter().flatten().map(|listed| &listed.value))
}
