// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a value begins with when a person chooses it, as a scene file writes it.

use wrensmith_link::message::{ChoiceInfo, FieldInfo, ValueKind, ValueNow};

use super::{Types, names};

/// Types can hold each other.
const DEEPEST: usize = 8;

/// Returns what a choice begins with. Our list has it where the smallest values make no sense, such as a lens that
/// sees nothing.
pub(super) fn of_choice(types: &Types, kind: &str, choice: &ChoiceInfo) -> Option<String> {
    choice_at(types, kind, choice, 0)
}

/// Returns what a value of a type begins with, or nothing when only the game can make one.
pub(super) fn of_type(types: &Types, kind: &str) -> Option<String> {
    type_at(types, kind, 0)
}

/// Writes the start value of a type as the engine told it.
pub(super) fn as_written(types: &Types, kind: &str, start: &ValueNow) -> Option<String> {
    text_of(types, kind, start, 0)
}

fn choice_at(types: &Types, kind: &str, choice: &ChoiceInfo, depth: usize) -> Option<String> {
    let name = format!("{kind}::{}", choice.name.as_str());
    if let Some(ours) = names::start_of(&name) {
        return Some(ours.to_owned());
    }
    let values = choice.fields.iter();
    let values: Option<Vec<_>> = values
        .map(|field| type_at(types, field.of.as_str(), depth.saturating_add(1)))
        .collect();
    Some(with_values(&name, &choice.fields, &values?))
}

fn type_at(types: &Types, kind: &str, depth: usize) -> Option<String> {
    let info = types.get(kind).filter(|_| depth < DEEPEST)?;
    if let Some(start) = &info.start {
        return text_of(types, kind, start, depth);
    }
    match &info.kind {
        ValueKind::Fields { fields } => {
            let values = fields.iter();
            let values: Option<Vec<_>> = values
                .map(|field| type_at(types, field.of.as_str(), depth.saturating_add(1)))
                .collect();
            Some(with_values(kind, fields, &values?))
        }
        ValueKind::Choices { choices } => {
            let mut all = choices.iter();
            all.find_map(|choice| choice_at(types, kind, choice, depth.saturating_add(1)))
        }
        _ => None,
    }
}

/// Writes a value as the engine told it.
fn text_of(types: &Types, kind: &str, value: &ValueNow, depth: usize) -> Option<String> {
    let info = types.get(kind).filter(|_| depth < DEEPEST)?;
    let inside = |fields: &[FieldInfo], values: &[ValueNow]| -> Option<Vec<String>> {
        let all = fields.iter().zip(values);
        all.map(|(field, value)| text_of(types, field.of.as_str(), value, depth.saturating_add(1)))
            .collect()
    };
    match (&info.kind, value) {
        (_, ValueNow::One(text)) => Some(text.as_str().to_owned()),
        (ValueKind::Fields { fields }, ValueNow::Fields(values)) => {
            Some(with_values(kind, fields, &inside(fields, values)?))
        }
        (ValueKind::Choices { choices }, ValueNow::Choice { name, values }) => {
            let choice = choices.iter().find(|choice| choice.name == *name)?;
            let name = format!("{kind}::{}", name.as_str());
            Some(with_values(
                &name,
                &choice.fields,
                &inside(&choice.fields, values)?,
            ))
        }
        (ValueKind::Optional { of }, ValueNow::Choice { values, .. }) => match &values[..] {
            [] => Some("None".to_owned()),
            [value] => text_of(types, of.as_str(), value, depth.saturating_add(1))
                .map(|text| format!("Some({text})")),
            _ => None,
        },
        _ => None,
    }
}

fn with_values(name: &str, fields: &[FieldInfo], values: &[String]) -> String {
    // The values of a pair have no name in front of them.
    let name = if name.starts_with('(') { "" } else { name };
    if fields.iter().any(|field| field.name.is_some()) {
        let all = fields.iter().zip(values).filter_map(|(field, value)| {
            let name = field.name.as_ref()?.as_str();
            Some(format!("{name}: {value}"))
        });
        return format!("{name} {{ {} }}", all.collect::<Vec<_>>().join(", "));
    }
    if fields.is_empty() {
        return name.to_owned();
    }
    format!("{name}({})", values.join(", "))
}
