// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What Bevy offers in one version, in a form that two versions can be compared by.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::parts::Read;

/// Everything we keep about one version of Bevy.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Snapshot {
    /// The version, such as `0.20.1`.
    pub bevy: String,
    /// The features of Bevy, each with all that it switches on, also itself.
    #[serde(default)]
    pub features: BTreeMap<String, BTreeSet<String>>,
    /// The types that programs can read, by their full name.
    pub types: BTreeMap<String, Kind>,
    /// Components and resources that Bevy does not list, as `crate::Name`.
    pub unlisted: BTreeMap<String, Source>,
}

/// What the source says about a part that Bevy does not list.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Source {
    /// `component` or `resource`.
    pub role: String,
    /// Whether our own list shows it to people, so a change matters to a project.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ours: bool,
    /// The public fields with their type as it is written.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    /// The choices of an enum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The code that makes the start value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// The short names of what it brings along.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub brings: BTreeSet<String>,
    /// The features of Bevy that a project needs for it. Nothing means that it is always there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// The values and choices that need other features.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub value_needs: BTreeMap<String, Vec<String>>,
}

/// One type.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Kind {
    /// `struct`, `enum`, `list` and so on.
    pub kind: String,
    /// `component`, `resource`, `asset`, or nothing for a value inside another.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    /// Who makes it a part that a file can name, when Bevy does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<Read>,
    /// The fields by name. A field of a choice is `Choice.field`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, Field>,
    /// The choices of an enum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The start value as a whole, for a type without fields of its own to say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// The components that this one brings along.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub brings: BTreeSet<String>,
    /// Whether a change replaces the whole component.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
    /// The features of Bevy that a project needs for it. Nothing means that it is always there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// The values and choices that need other features.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub value_needs: BTreeMap<String, Vec<String>>,
}

/// One field.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Field {
    /// The full name of its type.
    #[serde(rename = "type")]
    pub ty: String,
    /// The start value as text, when Bevy has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

/// `a::b::Name<c::D>` becomes `Name`.
#[must_use]
pub fn short(path: &str) -> &str {
    let path = path.split('<').next().unwrap_or(path);
    path.rsplit("::").next().unwrap_or(path)
}

/// `a::b::Name<c::D>` becomes `a::Name`.
#[must_use]
pub fn in_crate(path: &str) -> String {
    let package = path.split("::").next().unwrap_or(path);
    format!("{package}::{}", short(path))
}

impl Snapshot {
    /// Follows a path such as `Perspective.0.fov` from a type to a field. A value that can be missing is no step.
    #[must_use]
    pub fn has_path(&self, ty: &str, path: &str) -> bool {
        let inside = ty.strip_prefix("core::option::Option<");
        let ty = inside.and_then(|it| it.strip_suffix('>')).unwrap_or(ty);
        if let Some(source) = self.unlisted.get(ty) {
            let whole = path == "0" && !source.choices.is_empty();
            return whole || source.fields.contains_key(path);
        }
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

    /// Whether another part brings this one along.
    #[must_use]
    pub fn is_brought(&self, ty: &str) -> bool {
        let listed = self.types.values().any(|it| it.brings.contains(ty));
        let brings = |it: &Source| it.brings.contains(short(ty));
        listed || self.unlisted.values().any(brings)
    }
}
