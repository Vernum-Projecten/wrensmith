// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! On which things the parts of Bevy do something, from `data/bevy`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

/// Our own list. `tools/bevy-values` holds it against Bevy, and its tests read both files as we do.
static OURS: LazyLock<Ours> = LazyLock::new(|| {
    let list = include_str!("../../../data/bevy/parts.toml");
    toml::from_str(list).unwrap_or_default()
});

/// The key of a name, which is `#Post` in the file.
const NAME: &str = "#";

/// What each part brings along, as Bevy says it.
static BROUGHT: LazyLock<BTreeMap<String, Brings>> = LazyLock::new(|| {
    let list = include_str!("../../../data/bevy/0.20.1.json");
    let of_bevy: OfBevy = serde_json::from_str(list).unwrap_or_default();
    let mut all = of_bevy.types;
    all.extend(of_bevy.unlisted);
    all
});

#[derive(Default, Deserialize)]
struct Ours {
    thing: BTreeMap<String, Thing>,
    part: BTreeMap<String, Part>,
}

/// What a part belongs on.
#[derive(Deserialize)]
struct Thing {
    say: String,
    /// It has a part of each list.
    has: Vec<Vec<String>>,
}

#[derive(Deserialize)]
struct Part {
    on: Option<String>,
}

#[derive(Default, Deserialize)]
struct OfBevy {
    types: BTreeMap<String, Brings>,
    /// The parts that Bevy leaves out of its own list. These have the last name of each part only.
    unlisted: BTreeMap<String, Brings>,
}

#[derive(Deserialize)]
struct Brings {
    #[serde(default)]
    brings: Vec<String>,
}

/// Why a part does nothing on a thing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Misplaced {
    /// What the part belongs on, such as "a lamp".
    pub on: &'static str,
    /// The parts that make the thing such a one, by their whole names.
    pub missing: Vec<&'static str>,
}

/// Returns what a part brings along. Bevy gives some of them with their last name only.
#[must_use]
pub fn brought_by(part: &str) -> &'static [String] {
    BROUGHT.get(part).map_or(&[], |it| &it.brings)
}

/// Says why a part does nothing beside these others, when `beside` is everything that the thing has.
#[must_use]
pub fn misplaced(part: &str, beside: &[&str]) -> Option<Misplaced> {
    let on = OURS.part.get(part)?.on.as_ref()?;
    let thing = OURS.thing.get(on)?;
    let has = |wanted: &str| {
        let last = wanted.rsplit("::").next().unwrap_or(wanted);
        let brings = |it: &&str| {
            let brought = brought_by(it).iter();
            brought.into_iter().any(|one| one == wanted || one == last)
        };
        beside.contains(&wanted) || beside.iter().any(brings)
    };
    let lists = thing.has.iter();
    let lists = lists.filter(|list| !list.iter().any(|it| has(it)));
    let missing: Vec<_> = lists.filter_map(|it| Some(it.first()?.as_str())).collect();
    (!missing.is_empty()).then_some(Misplaced {
        on: &thing.say,
        missing,
    })
}

/// The same for the parts that stand in the file, by their keys. Another scene or a part of the game can bring along what is
/// missing, and nobody knows that from the file, so this says nothing then.
#[must_use]
pub fn misplaced_in_file(part: &str, beside: &[&str]) -> Option<Misplaced> {
    let is_known = |it: &&str| *it == NAME || BROUGHT.contains_key(*it);
    let all_known = beside.iter().all(is_known);
    all_known.then(|| misplaced(part, beside)).flatten()
}

#[cfg(test)]
mod tests {
    use super::{BROUGHT, OURS, misplaced, misplaced_in_file};

    const LINES: &str = "bevy_pbr::wireframe::WireframeColor";
    const MESH: &str = "bevy_mesh::components::Mesh3d";

    #[test]
    fn a_part_that_stands_alone_names_what_is_missing() {
        let wrong = misplaced(LINES, &[LINES]).unwrap();
        assert_eq!(wrong.on, "a shape that shows its triangles");
        assert_eq!(wrong.missing, [MESH, "bevy_pbr::wireframe::Wireframe"]);
        let wrong = misplaced(LINES, &[MESH]).unwrap();
        assert_eq!(wrong.missing, ["bevy_pbr::wireframe::Wireframe"]);
        let all = [MESH, "bevy_pbr::wireframe::Wireframe", LINES];
        assert_eq!(misplaced(LINES, &all), None);
        assert_eq!(misplaced(MESH, &[]), None, "it works on everything");
        assert_eq!(misplaced("village::House", &[]), None);
    }

    /// A text of a menu brings its box along.
    #[test]
    fn what_another_part_brings_along_counts() {
        let edge = "bevy_ui::ui_node::Outline";
        assert!(misplaced(edge, &[]).is_some());
        assert_eq!(misplaced(edge, &["bevy_ui::widget::text::Text"]), None);
    }

    #[test]
    fn nobody_knows_what_a_part_of_the_game_brings_along() {
        assert!(misplaced_in_file(LINES, &["#", LINES]).is_some());
        for other in ["village::House", "houses.bsn"] {
            assert_eq!(misplaced_in_file(LINES, &[LINES, other]), None);
        }
    }

    #[test]
    fn both_files_are_read() {
        assert!(OURS.part.values().filter(|it| it.on.is_some()).count() > 100);
        assert!(BROUGHT.values().any(|it| !it.brings.is_empty()));
        for part in OURS.part.values() {
            let thing = part.on.as_ref().map(|on| OURS.thing.get(on));
            assert!(!matches!(thing, Some(None)), "{:?}", part.on);
        }
    }
}
