// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Our own list, `data/bevy/parts.toml`: the plain name, group and first values of each part.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::snapshot::Snapshot;

/// The whole list.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    /// The groups of the window "Add component", in order.
    pub groups: Vec<(String, String)>,
    /// What a person sees, by the name in Bevy.
    pub part: BTreeMap<String, Part>,
    /// What Bevy keeps for itself.
    pub inside_bevy: BTreeSet<String>,
}

/// One component or resource.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The name in our words.
    pub name: String,
    /// The key of its group.
    pub group: String,
    /// Where a person meets it.
    #[serde(rename = "use")]
    pub place: Place,
    /// How we read it. Without this, Bevy lists it.
    #[serde(default)]
    pub read: Read,
    /// What adds it, when no other part in Bevy brings it along.
    #[serde(default)]
    pub by: Option<String>,
    /// The values that show first: path, our name and the unit.
    #[serde(default)]
    pub first: Vec<Vec<String>>,
}

/// Where a person meets a part.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// In the window "Add component".
    Add,
    /// Beside another part, which brings it along or has a switch for it.
    With,
    /// In the settings of the scene.
    Scene,
    /// While the game plays.
    Play,
}

/// How we get its values.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Read {
    /// Bevy lists it.
    #[default]
    Listed,
    /// Bevy can read it, and we have to add it to the list of types.
    WeList,
    /// Bevy cannot read it, so we write its fields ourselves.
    Own,
}

impl Parts {
    /// Says what is missing, unknown or written wrong.
    #[must_use]
    pub fn problems(&self, bevy: &Snapshot) -> Vec<String> {
        let mut out = Vec::new();
        let shown = |role: &str| role == "component" || role == "resource";
        let in_bevy = bevy
            .types
            .iter()
            .filter(|(_, kind)| shown(&kind.role))
            .map(|(name, _)| name)
            .chain(bevy.unlisted.keys());
        let known: BTreeSet<&String> = in_bevy.collect();
        let ours: BTreeSet<&String> = self.part.keys().chain(&self.inside_bevy).collect();
        for name in known.difference(&ours) {
            out.push(format!("new in Bevy, not in our list: {name}"));
        }
        for name in ours.difference(&known) {
            out.push(format!("in our list, not in Bevy: {name}"));
        }
        for name in self.part.keys().filter(|it| self.inside_bevy.contains(*it)) {
            out.push(format!("twice in our list: {name}"));
        }
        let groups: BTreeSet<&str> = self.groups.iter().map(|(key, _)| key.as_str()).collect();
        let mut names = BTreeMap::new();
        for (ty, part) in &self.part {
            if !groups.contains(part.group.as_str()) {
                out.push(format!("no group {}: {ty}", part.group));
            }
            if let Some(other) = names.insert((&part.name, part.place == Place::Scene), ty) {
                out.push(format!("two parts are called {}: {other}, {ty}", part.name));
            }
            let listed = bevy.types.contains_key(ty);
            if listed != (part.read == Read::Listed) {
                out.push(format!("`read` is wrong: {ty}"));
            }
            let role = bevy.types.get(ty).map(|it| &it.role);
            let role = role.or_else(|| bevy.unlisted.get(ty).map(|it| &it.role));
            if role.is_some_and(|it| (it == "resource") != (part.place == Place::Scene)) {
                out.push(format!("only a resource belongs to the scene: {ty}"));
            }
            if part.place == Place::With && part.by.is_none() && !bevy.is_brought(ty) {
                out.push(format!(
                    "nothing brings it along, say `by` what adds it: {ty}"
                ));
            }
            for field in &part.first {
                let (2 | 3, Some(path)) = (field.len(), field.first()) else {
                    out.push(format!(
                        "a value needs a path, a name and maybe a unit: {ty}"
                    ));
                    continue;
                };
                let opaque = bevy.types.get(ty).is_some_and(|it| it.kind == "opaque");
                if known.contains(ty) && !opaque && !bevy.has_path(ty, path) {
                    out.push(format!("no value {path}: {ty}"));
                }
            }
        }
        out
    }
}
