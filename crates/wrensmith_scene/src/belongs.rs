// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! On which things the parts of Bevy do something, from `data/bevy`.

use std::collections::{BTreeMap, BTreeSet};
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

/// The crates that the parts of Bevy come from, such as `bevy_light`. An add-on can have a name like these.
static CRATES: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    let all = BROUGHT.keys().filter_map(|it| it.split_once("::"));
    all.map(|(first, _)| first).collect()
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

/// Says what a part needs beside these others, when `beside` is everything that the thing has.
#[must_use]
pub fn lacking(part: &str, beside: &[&str]) -> Option<Misplaced> {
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

/// Says why a part does nothing on a thing that has these parts, or stands so in its file.
///
/// It says nothing when something of them is not of Bevy, such as a component of the game or another scene. Code that
/// nobody knows here can bring along what is missing, and a wrong word is worse than none.
#[must_use]
pub fn misplaced(part: &str, beside: &[&str]) -> Option<Misplaced> {
    let all_known = beside.iter().all(|it| is_known(it));
    all_known.then(|| lacking(part, beside)).flatten()
}

/// Whether a part of Bevy works on a camera and changes what it shows, such as Bloom. `part` is its whole name.
#[must_use]
pub fn is_for_a_camera(part: &str) -> bool {
    const ON: [&str; 3] = ["camera", "camera or probe", "camera or sun"];
    let on = OURS.part.get(part).and_then(|part| part.on.as_deref());
    on.is_some_and(|on| ON.contains(&on))
}

/// Whether a key in a scene is a name or a part of Bevy, and nothing of the game, of an add-on or of another scene.
#[must_use]
pub fn is_known(key: &str) -> bool {
    key == NAME || is_of_bevy(key)
}

/// Whether a part comes from Bevy, with every type between its `<` and `>`.
fn is_of_bevy(part: &str) -> bool {
    let types = part.split(['<', '>', ',', ' ']).filter(|it| !it.is_empty());
    let mut crates = types.map(|it| it.split_once("::").map_or(it, |(first, _)| first));
    BROUGHT.contains_key(part) || crates.all(|it| CRATES.contains(it))
}

#[cfg(test)]
mod tests {
    use super::{BROUGHT, OURS, is_for_a_camera, lacking, misplaced};

    const LINES: &str = "bevy_pbr::wireframe::WireframeColor";
    const MESH: &str = "bevy_mesh::components::Mesh3d";
    const CAMERA: &str = "bevy_camera::components::Camera3d";
    const TURNS: &str =
        "bevy_camera_controller::pan_orbit_camera::controller::component::PanOrbitCamera";
    const ANCHOR: &str =
        "bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicator";

    #[test]
    fn a_part_that_stands_alone_names_what_is_missing() {
        let wrong = lacking(ANCHOR, &[ANCHOR]).unwrap();
        assert_eq!(wrong.on, "a camera that turns around a point");
        assert_eq!(wrong.missing, [CAMERA, TURNS]);
        assert_eq!(lacking(ANCHOR, &[CAMERA]).unwrap().missing, [TURNS]);
        assert_eq!(lacking(ANCHOR, &[CAMERA, TURNS, ANCHOR]), None);
        assert_eq!(lacking(MESH, &[]), None, "it works on everything");
        assert_eq!(lacking("village::House", &[]), None);
    }

    /// A text of a menu brings its box along.
    #[test]
    fn what_another_part_brings_along_counts() {
        let edge = "bevy_ui::ui_node::Outline";
        assert!(lacking(edge, &[]).is_some());
        assert_eq!(lacking(edge, &["bevy_ui::widget::text::Text"]), None);
    }

    #[test]
    fn nobody_knows_what_a_part_of_the_game_brings_along() {
        assert!(misplaced(LINES, &["#", LINES]).is_some());
        let material = "bevy_pbr::mesh_material::MeshMaterial3d<village::Water>";
        let add_on = "bevy_rapier3d::Collider";
        for other in ["village::House", ":\"houses.bsn\"", material, add_on] {
            assert_eq!(misplaced(LINES, &[LINES, other]), None, "{other}");
        }
        // Bevy has more parts than its list, and none of them brings a shape.
        let inner = "bevy_light::cluster::VisibleClusterableObjects";
        assert!(misplaced(LINES, &[LINES, inner]).is_some());
    }

    #[test]
    fn what_changes_the_picture_of_a_camera_is_known() {
        assert!(is_for_a_camera("bevy_post_process::bloom::settings::Bloom"));
        assert!(is_for_a_camera("bevy_light::probe::EnvironmentMapLight"));
        for other in [MESH, "bevy_light::spot_light::SpotLight", "village::House"] {
            assert!(!is_for_a_camera(other), "{other}");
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
