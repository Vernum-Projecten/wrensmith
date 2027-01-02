// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pictures that an edit brings for a place where a wrong one ends the whole game.

use std::collections::BTreeSet;

use wrensmith_bsn::{Fields, Limits, PartKind, Value, ValueKind, read_value};

use super::{Command, Edit};
use crate::document::{Document, PartView};

/// Light from a picture of the sky. The graphics card of the player refuses to draw with a flat picture in it.
const SKY_LIGHT: &str = "bevy_light::probe::EnvironmentMapLight";

/// Its fields for pictures.
const PICTURES: [&str; 2] = ["diffuse_map", "specular_map"];

impl Command {
    /// Returns the files of the pictures that it gives to `EnvironmentMapLight`, as they are written. Each needs the
    /// six sides of a cube.
    #[must_use]
    pub fn sky_pictures(&self) -> BTreeSet<String> {
        self.edits.iter().flat_map(of_edit).collect()
    }
}

fn of_edit(edit: &Edit) -> Vec<String> {
    if let Edit::SetValue {
        part, field, value, ..
    } = edit
    {
        let is_one = part == SKY_LIGHT && PICTURES.contains(&field.to_string().as_str());
        let value = is_one.then(|| read_value(value, Limits::default()).ok());
        return value.flatten().iter().filter_map(file).collect();
    }
    let document = edit.brings().and_then(|text| Document::read(text).ok());
    let Some(document) = document else {
        return Vec::new();
    };
    let things = document.all_things().into_iter();
    let things = things.filter_map(|thing| document.thing(thing));
    things
        .flat_map(|thing| thing.parts().flat_map(of_part).collect::<Vec<_>>())
        .collect()
}

fn of_part(part: PartView<'_>) -> Vec<String> {
    let Some(PartKind::Component {
        path,
        fields: Fields::Named { values, .. },
    }) = part.read().map(|part| part.kind)
    else {
        return Vec::new();
    };
    if path.type_path() != SKY_LIGHT {
        return Vec::new();
    }
    let pictures = values.iter().filter(|it| PICTURES.contains(&it.name));
    pictures.filter_map(|it| file(&it.value)).collect()
}

fn file(value: &Value<'_>) -> Option<String> {
    match &value.kind {
        ValueKind::Text(file) => Some(file.clone().into_owned()),
        _ => None,
    }
}
