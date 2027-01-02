// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Comparing one part in three versions, value by value.

use std::collections::BTreeSet;

use wrensmith_bsn::trivia::{Piece, next_piece};
use wrensmith_bsn::{Fields, Limits, NamedValue, Part, PartKind, Value, ValueKind, read_part};

use crate::edit::Step;

/// Something in the common start, in the scene and in the file.
pub(super) type Three<T> = [T; 3];

/// A value that is not the same in all three.
#[derive(Debug)]
pub(super) struct Differs {
    pub(super) way: Vec<Step>,
    pub(super) texts: Three<Option<String>>,
}

/// Returns a text without the space and the last commas that mean nothing. A comment counts.
pub(crate) fn plain(text: &str) -> String {
    let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let (mut plain, mut at) = (String::with_capacity(text.len()), 0);
    while let Some(found) = next_piece(text, at) {
        let piece = text.get(at..found.end).unwrap_or_default();
        at = found.end;
        if found.piece == Piece::Space {
            continue;
        }
        if plain.ends_with(is_word) && piece.starts_with(is_word) {
            plain.push(' ');
        }
        if found.piece != Piece::Other {
            plain.push_str(piece);
            continue;
        }
        for letter in piece.chars() {
            if matches!(letter, ')' | '}') && plain.ends_with(',') {
                plain.pop();
            }
            plain.push(letter);
        }
    }
    plain
}

/// Returns the values that differ, or nothing when the parts cannot be compared value by value.
pub(super) fn compare(parts: Three<&str>) -> Option<Vec<Differs>> {
    let [start, yours, file] = parts.map(|part| read_part(part, Limits::default()).ok());
    let parts = [start?, yours?, file?];
    let [start, yours, file] = parts.each_ref().map(fields_of);
    let mut found = Vec::new();
    walk([start?, yours?, file?], &[], &mut found).then_some(found)
}

const fn fields_of<'p, 't>(part: &'p Part<'t>) -> Option<&'p Fields<'t>> {
    match &part.kind {
        PartKind::Component { fields, .. }
        | PartKind::Template { fields, .. }
        | PartKind::TemplateValue { fields, .. } => Some(fields),
        _ => None,
    }
}

/// Goes into the values of a type. Returns false when they have another form in one of the three.
fn walk(fields: Three<&Fields<'_>>, way: &[Step], found: &mut Vec<Differs>) -> bool {
    let count = |fields: &Fields<'_>| match fields {
        Fields::Listed { values, .. } => Some(values.len()),
        _ => None,
    };
    let [start, yours, file] = fields.map(count);
    if start != yours || yours != file {
        return false;
    }
    let steps = fields.map(steps_of);
    // A value that is written twice cannot be changed by its name.
    let is_written_twice =
        |steps: &Vec<Step>| steps.iter().collect::<BTreeSet<_>>().len() < steps.len();
    if steps.iter().any(is_written_twice) {
        return false;
    }
    let steps: BTreeSet<Step> = steps.into_iter().flatten().collect();
    for step in steps {
        let values = fields.map(|fields| value_at(fields, &step));
        let [start, yours, file] = values.map(|value| value.map(|value| plain(value.text)));
        if start == yours && yours == file {
            continue;
        }
        let mut way = way.to_vec();
        way.push(step);
        if !walk_inside(values, &way, found) {
            let texts = values.map(|value| value.map(|value| value.text.to_owned()));
            found.push(Differs { way, texts });
        }
    }
    true
}

/// Goes into a value when it is the same type in all three. A point or a rotation is one value, and so is a list,
/// because its rows have no names (ADR 0062).
fn walk_inside(values: Three<Option<&Value<'_>>>, way: &[Step], found: &mut Vec<Differs>) -> bool {
    let inside = values.map(|value| match &value?.kind {
        ValueKind::Type { path, fields } => Some((path.type_path(), fields)),
        _ => None,
    });
    let [Some(start), Some(yours), Some(file)] = inside else {
        return false;
    };
    let is_same_type = start.0 == yours.0 && yours.0 == file.0;
    let mut all = values.into_iter().flatten();
    let is_one_value = all.clone().all(is_numbers) || all.any(|value| value.rows().is_some());
    is_same_type && !is_one_value && walk([start.1, yours.1, file.1], way, found)
}

fn steps_of(fields: &Fields<'_>) -> Vec<Step> {
    match fields {
        Fields::None => Vec::new(),
        Fields::Named { values, .. } => {
            let steps = values.iter().map(|value| {
                let name = value.name.to_owned();
                if value.is_property {
                    Step::Property(name)
                } else {
                    Step::Name(name)
                }
            });
            steps.collect()
        }
        Fields::Listed { values, .. } => (0..values.len()).map(Step::Number).collect(),
    }
}

/// Finds a value. The last one of a name counts.
fn value_at<'v, 't>(fields: &'v Fields<'t>, step: &Step) -> Option<&'v Value<'t>> {
    match (fields, step) {
        (Fields::Listed { values, .. }, Step::Number(at)) => {
            values.get(*at).map(|value| &value.value)
        }
        (Fields::Named { values, .. }, Step::Name(name) | Step::Property(name)) => {
            let is_property = matches!(step, Step::Property(_));
            let is_it =
                |value: &&NamedValue<'t>| value.name == name && value.is_property == is_property;
            values.iter().rfind(is_it).map(|value| &value.value)
        }
        _ => None,
    }
}

fn is_numbers(value: &Value<'_>) -> bool {
    match &value.kind {
        ValueKind::Int(_) | ValueKind::Float(_) => true,
        ValueKind::Type { fields, .. } => match fields {
            Fields::None => false,
            Fields::Named { values, .. } => values.iter().all(|value| is_numbers(&value.value)),
            Fields::Listed { values, .. } => values.iter().all(|value| is_numbers(&value.value)),
        },
        _ => false,
    }
}
