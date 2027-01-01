// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Our own names for the parts of Bevy, from `data/bevy/parts.toml`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use serde::Deserialize;

/// The list as it was when the app was built. `tools/bevy-values` holds it against Bevy.
static NAMES: LazyLock<Names> = LazyLock::new(|| {
    let list = include_str!("../../../../data/bevy/parts.toml");
    toml::from_str(list).unwrap_or_else(|error| {
        tracing::error!(%error, "the names of the parts cannot be read");
        Names::default()
    })
});

#[derive(Debug, Default, Deserialize)]
pub(super) struct Names {
    part: BTreeMap<String, PartName>,
    /// What Bevy keeps for itself.
    inside_bevy: BTreeSet<String>,
}

/// What we say about one part.
#[derive(Debug, Deserialize)]
pub(super) struct PartName {
    pub(super) name: String,
    /// The values that show first: the way to it, our name, and sometimes the unit.
    #[serde(default)]
    first: Vec<Vec<String>>,
}

/// What we say about one value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ValueName<'n> {
    pub(super) name: &'n str,
    pub(super) unit: Option<&'n str>,
}

/// Returns what we say about a part, when Bevy has it.
pub(super) fn part(kind: &str) -> Option<&'static PartName> {
    NAMES.part.get(kind)
}

/// Whether a person has nothing to do with a part, or meets it in another place of the window.
pub(super) fn is_hidden(kind: &str) -> bool {
    // The field above the parts has the name, and the tree of the scene has the others.
    let elsewhere = [
        "bevy_ecs::name::Name",
        "bevy_ecs::hierarchy::ChildOf",
        "bevy_ecs::hierarchy::Children",
    ];
    elsewhere.contains(&kind) || NAMES.inside_bevy.contains(kind)
}

impl PartName {
    /// Returns our name for a value and its place in our order.
    pub(super) fn value(&self, way: &str) -> Option<(usize, ValueName<'_>)> {
        let all = self.first.iter().enumerate();
        let found = all.filter_map(|(at, value)| match &value[..] {
            [known, name, unit @ ..] if known == way => {
                let unit = unit.first().map(String::as_str);
                Some((at, ValueName { name, unit }))
            }
            _ => None,
        });
        found.take(1).next()
    }
}

/// Makes words of a name in the code, such as `Leg length` of `leg_length`.
pub(super) fn in_words(name: &str) -> String {
    let words = name.trim_matches('_').replace('_', " ");
    let mut letters = words.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

/// Returns the last name of a type, such as `Mesh3d` of `bevy_mesh::components::Mesh3d`.
pub(super) fn short(kind: &str) -> &str {
    let outer = kind.split('<').next().unwrap_or(kind);
    outer.rsplit("::").next().unwrap_or(outer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_bevy_has_our_names() {
        let place = part("bevy_transform::components::transform::Transform").unwrap();
        assert_eq!(place.name, "Transform");
        let (at, turn) = place.value("rotation").unwrap();
        assert_eq!((at, turn.name, turn.unit), (1, "Rotation", Some("deg")));
        assert_eq!(place.value("nothing"), None);
        assert!(is_hidden(
            "bevy_transform::components::global_transform::GlobalTransform"
        ));
        assert!(!is_hidden("village::House"));
    }

    #[test]
    fn a_name_of_the_code_becomes_words() {
        assert_eq!(in_words("leg_length"), "Leg length");
        assert_eq!(in_words("_x"), "X");
        assert_eq!(in_words(""), "");
        assert_eq!(short("a::b::Choice<c::d::Inner>"), "Choice");
    }
}
