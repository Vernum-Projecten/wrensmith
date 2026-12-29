// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What Bevy offers in one version, in a form that two versions can be compared by.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Everything we keep about one version of Bevy.
#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Snapshot {
    /// The version, such as `0.20.1`.
    pub bevy: String,
    /// The types that programs can read, by their full name.
    pub types: BTreeMap<String, Kind>,
    /// Components in the source that Bevy does not list, as `crate::Name`.
    pub unlisted: BTreeSet<String>,
}

/// One type.
#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Kind {
    /// `struct`, `enum`, `list` and so on.
    pub kind: String,
    /// `component`, `resource`, `asset`, or nothing for a value inside another.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    /// The fields by name. A field of a choice is `Choice.field`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, Field>,
    /// The choices of an enum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The components that this one brings along.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub brings: BTreeSet<String>,
    /// Whether a change replaces the whole component.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// One field.
#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Field {
    /// The full name of its type.
    #[serde(rename = "type")]
    pub ty: String,
    /// The start value as text, when Bevy has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

impl Snapshot {
    /// Follows a path such as `Perspective.0.fov` from a type to a field.
    #[must_use]
    pub fn has_path(&self, ty: &str, path: &str) -> bool {
        let Some(kind) = self.types.get(ty) else {
            return false;
        };
        if path == "0" && !kind.choices.is_empty() {
            return true;
        }
        kind.fields.iter().any(|(name, field)| {
            path == name
                || path
                    .strip_prefix(name.as_str())
                    .and_then(|rest| rest.strip_prefix('.'))
                    .is_some_and(|rest| self.has_path(&field.ty, rest))
        })
    }
}
