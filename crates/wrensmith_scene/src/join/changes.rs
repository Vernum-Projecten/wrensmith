// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is different about the parts of one thing.

use std::collections::BTreeSet;

use super::Topic;
use super::values::{Three, compare, plain};
use super::version::{NAME, Row, Version, Written, comments_in};
use crate::document::key_of;
use crate::edit::{FieldPath, Step};

/// What a change puts in the place of something. The texts have numbers in the place of names.
#[derive(Debug)]
pub(super) enum What {
    /// All parts of a group.
    Group(Three<Vec<Written>>),
    /// One value.
    Value(Vec<Step>, Three<Option<String>>),
}

/// A change of the scene, of the file or of both.
#[derive(Debug)]
pub(super) struct PartChange {
    pub(super) topic: Topic,
    pub(super) group: String,
    pub(super) what: What,
    pub(super) by_yours: bool,
    pub(super) by_file: bool,
    /// Both did the same.
    pub(super) is_same: bool,
}

impl PartChange {
    fn new(topic: Topic, group: &str, what: What) -> Self {
        let [start, yours, file] = match &what {
            What::Group(parts) => parts.each_ref().map(|parts| Some(all_plain(parts))),
            What::Value(_, texts) => {
                let texts = texts.each_ref();
                texts.map(|text| text.as_deref().map(|text| vec![(plain(text), "")]))
            }
        };
        let (by_yours, by_file, is_same) = (yours != start, file != start, yours == file);
        Self {
            topic,
            group: group.to_owned(),
            what,
            by_yours,
            by_file,
            is_same,
        }
    }

    pub(super) fn clashes(&self) -> bool {
        self.by_yours && self.by_file && !self.is_same && !self.only_comments_in_file()
    }

    /// Whether the file only has other comments beside the parts. They stay where they are, whatever the scene changes.
    fn only_comments_in_file(&self) -> bool {
        let What::Group([start, yours, file]) = &self.what else {
            return false;
        };
        let cores = |parts: &[Written]| -> Vec<String> {
            parts.iter().map(|part| plain(&part.core)).collect()
        };
        cores(start) == cores(file) && yours.len() == file.len()
    }

    /// Whether a person sees something other than a comment change.
    pub(super) fn is_seen(&self) -> bool {
        let [start, yours, file] = self.texts().map(|text| text.map(|text| plain(&text)));
        start != yours || start != file
    }

    /// Returns the texts for a person, still with numbers.
    pub(super) fn texts(&self) -> Three<Option<String>> {
        match &self.what {
            What::Group(parts) => parts.each_ref().map(|parts| {
                let parts = parts.iter().map(|part| &*part.core);
                let text = parts.collect::<Vec<_>>().join(" ");
                (!text.is_empty()).then_some(text)
            }),
            What::Value(_, texts) => texts.clone(),
        }
    }
}

fn all_plain(parts: &[Written]) -> Vec<(String, &str)> {
    let parts = parts.iter();
    parts
        .map(|part| (plain(&part.core), &*part.beside))
        .collect()
}

/// Compares the parts of a thing of the common start. Where it is gone, nothing about it changed.
pub(super) fn of_parts(versions: &Three<Version<'_>>, row: Row) -> Vec<PartChange> {
    let [start, yours, file] = versions;
    let yours = if yours.has(row) { yours } else { start };
    let file = if file.has(row) { file } else { start };
    if yours.is_written_as(start, row) && file.is_written_as(start, row) {
        return Vec::new();
    }
    let mut groups = [start, yours, file].map(|version| version.groups(row));
    let names = groups.iter().flat_map(|groups| groups.keys().cloned());
    let names: BTreeSet<String> = names.collect();
    let mut found = Vec::new();
    for name in names {
        let parts = groups
            .each_mut()
            .map(|groups| groups.remove(&name).unwrap_or_default());
        let [start, yours, file] = parts.each_ref().map(|parts| all_plain(parts));
        if start == yours && yours == file {
            continue;
        }
        if name == NAME {
            found.push(PartChange::new(Topic::Name, NAME, What::Group(parts)));
            continue;
        }
        if let Some((part, values)) = in_values(&parts) {
            found.extend(values.into_iter().map(|value| {
                let topic = Topic::Value {
                    part: part.clone(),
                    field: FieldPath::from_steps(value.way.clone()),
                };
                PartChange::new(topic, &name, What::Value(value.way, value.texts))
            }));
        } else {
            found.push(PartChange::new(
                Topic::Part(name.clone()),
                &name,
                What::Group(parts),
            ));
        }
    }
    found
}

/// Compares value by value when each version has one part with the same key.
fn in_values(parts: &Three<Vec<Written>>) -> Option<(String, Vec<super::values::Differs>)> {
    let [[start], [yours], [file]] = parts.each_ref().map(Vec::as_slice) else {
        return None;
    };
    let key = key_of(&start.core)?;
    if key_of(&yours.core)? != key || key_of(&file.core)? != key {
        return None;
    }
    let found = compare([&start.core, &yours.core, &file.core])?;
    // A value that goes takes the comments beside it along, and the file can have a new one there.
    let goes = found
        .iter()
        .any(|value| matches!(&value.texts, [Some(_), None, _]));
    let has_new_comments = comments_in(&file.core) != comments_in(&start.core);
    (!goes || !has_new_comments).then_some((key, found))
}
