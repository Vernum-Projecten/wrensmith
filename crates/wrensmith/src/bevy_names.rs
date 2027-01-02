// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Our own names for the parts of Bevy and what they need, from `data/bevy`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use serde::Deserialize;
use wrensmith_project::features::Wanted;
use wrensmith_project::loader::CRATE;
use wrensmith_project::scenes::FileKind;
use wrensmith_scene::brought_by;

/// The list as it was when the app was built. `tools/bevy-values` holds it against Bevy.
static NAMES: LazyLock<Names> = LazyLock::new(|| {
    let list = include_str!("../../../data/bevy/parts.toml");
    let mut names: Names = toml::from_str(list).unwrap_or_else(|error| {
        tracing::error!(%error, "the names of the parts cannot be read");
        Names::default()
    });
    let headings = list.lines().filter_map(|line| {
        let kind = line.strip_prefix("[part.\"")?.strip_suffix("\"]")?;
        Some(kind.to_owned())
    });
    names.order = headings.collect();
    for curve in curves() {
        let whole = format!("{CURVE}::{}", curve.name);
        names.choice.insert(whole.clone(), vec![curve.ours.clone()]);
        if let Some(begins) = &curve.begins {
            names.begins.insert(whole, begins.clone());
        }
    }
    names
});

/// The choice of a ready curve. No component of Bevy 0.20.1 has one, and those of a game can.
pub(crate) const CURVE: &str = "bevy_curve::easing::EaseFunction";

/// A ready curve, from `data/bevy/curves.toml`. A test of the engine holds that list against Bevy.
#[derive(Debug, Deserialize, PartialEq)]
pub(crate) struct Curve {
    pub(crate) name: String,
    /// Our name for it.
    ours: String,
    begins: Option<String>,
    /// How far it is at each moment, which are all equally long.
    pub(crate) goes: Vec<f32>,
}

/// Returns the ready curves, with the usual ones first.
pub(crate) fn curves() -> &'static [Curve] {
    #[derive(Default, Deserialize)]
    struct Curves {
        curve: Vec<Curve>,
    }
    static CURVES: LazyLock<Vec<Curve>> = LazyLock::new(|| {
        let list = include_str!("../../../data/bevy/curves.toml");
        let curves: Curves = toml::from_str(list).unwrap_or_else(|error| {
            tracing::error!(%error, "the curves cannot be read");
            Curves::default()
        });
        curves.curve
    });
    &CURVES
}

/// The parts that the 3D view is built without. A test of the engine holds the list against it.
static NOT_IN_VIEW: LazyLock<BTreeSet<&str>> = LazyLock::new(|| {
    let list = include_str!("../../../data/bevy/not-in-view.txt");
    list.lines().filter(|line| !line.starts_with('#')).collect()
});

/// The part with the shape of a thing in 3D.
pub(crate) const MESH: &str = "bevy_mesh::components::Mesh3d";

/// The usual material of such a shape.
pub(crate) const MATERIAL: &str =
    "bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>";

#[derive(Debug, Default, Deserialize)]
struct Names {
    /// The groups of the window "Add component", in order: the key and our name.
    groups: Vec<(String, String)>,
    part: BTreeMap<String, PartName>,
    /// The parts in the order of the file, with the usual ones of a group first.
    #[serde(skip)]
    order: Vec<String>,
    /// What Bevy keeps for itself.
    inside_bevy: BTreeSet<String>,
    /// What a computer has to have, by the word in `runs_on`.
    computer: BTreeMap<String, Computer>,
    /// What a choice begins with when a person chooses it, by its whole name.
    begins: BTreeMap<String, String>,
    /// Our name for a choice and sometimes what it does, by its whole name in Bevy.
    choice: BTreeMap<String, Vec<String>>,
    /// The least of a number and sometimes the most, by its part and the way to it.
    limits: BTreeMap<String, Vec<String>>,
    /// What Bevy makes of a whole file: the kind of file, and sometimes what a value names in it.
    file: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct Computer {
    say: String,
}

/// What we say about one part.
#[derive(Debug, Deserialize)]
pub(crate) struct PartName {
    pub(crate) name: String,
    /// What it does, in our own words.
    pub(crate) says: Option<String>,
    /// The key of its group.
    pub(crate) group: String,
    /// Where a person meets it.
    #[serde(rename = "use")]
    place: String,
    /// What it belongs on, when it does nothing on other things. Each word for a camera begins with that.
    #[serde(default)]
    on: Option<String>,
    /// How a scene file reads it, when that is not the usual way.
    #[serde(default)]
    read: Option<String>,
    /// The features of Bevy that the game gets with it.
    #[serde(default)]
    pub(crate) needs: Vec<String>,
    /// The features of `wrensmith_loader` that read it in the game.
    #[serde(default)]
    pub(crate) loader: Vec<String>,
    /// The lines that the code of the game has to have as well.
    #[serde(default)]
    pub(crate) code: Vec<String>,
    /// What a computer has to have.
    #[serde(default)]
    runs_on: Option<String>,
    /// What a person has to do first.
    #[serde(default)]
    pub(crate) before: Option<String>,
    /// The values that a person has to give before the part is added.
    #[serde(default)]
    choose: Vec<String>,
    /// The values that show first: the way to it, our name, and sometimes the unit.
    #[serde(default)]
    first: Vec<Vec<String>>,
    /// The values that hardly anybody needs: the way to it, our name, and what it does.
    #[serde(default)]
    seldom: Vec<[String; 3]>,
    /// The values below another one that keep their place: the way to it, our name, and sometimes the unit.
    #[serde(default)]
    below: Vec<Vec<String>>,
    /// The ranges that have to go up from 0 to 1.
    #[serde(default)]
    shares: Vec<String>,
}

/// What we say about one value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ValueName<'n> {
    pub(crate) name: &'n str,
    pub(crate) unit: Option<&'n str>,
}

/// Returns what we say about a part, when Bevy has it.
pub(crate) fn part(kind: &str) -> Option<&'static PartName> {
    NAMES.part.get(kind)
}

/// Whether a crate is one of Bevy itself. Others begin with `bevy_` too.
pub(crate) fn is_crate_of_bevy(name: &str) -> bool {
    let mut kinds = NAMES.part.keys().chain(&NAMES.inside_bevy);
    kinds.any(|kind| kind.split("::").next() == Some(name))
}

/// Returns every text of ours that says what something does.
#[cfg(test)]
pub(crate) fn own_texts() -> Vec<&'static str> {
    let of_values = |part: &'static PartName| part.seldom.iter().map(|[_, _, says]| says.as_str());
    let parts = NAMES.part.values();
    let all = parts.flat_map(|part| part.says.as_deref().into_iter().chain(of_values(part)));
    all.collect()
}

/// Returns the features that the crates of the game need for some parts, each once.
pub(crate) fn wanted(parts: &[&PartName]) -> Vec<Wanted> {
    let all = |of: fn(&PartName) -> &Vec<String>| {
        let names: BTreeSet<&String> = parts.iter().flat_map(|part| of(part)).collect();
        names.into_iter().cloned().collect()
    };
    let all = [
        Wanted {
            of: "bevy",
            features: all(|part| &part.needs),
            may_be_missing: false,
        },
        // A game without the loader gets its line in another question.
        Wanted {
            of: CRATE,
            features: all(|part| &part.loader),
            may_be_missing: true,
        },
    ];
    let all = all.into_iter().filter(|one| !one.features.is_empty());
    all.collect()
}

/// Returns what a choice of Bevy begins with, when its smallest values make no sense.
pub(crate) fn start_of(choice: &str) -> Option<&'static str> {
    NAMES.begins.get(choice).map(String::as_str)
}

/// Returns the least that a number of Bevy can be, and sometimes the most, as a scene file writes them.
pub(crate) fn limits(part: &str, way: &str) -> Option<(&'static str, Option<&'static str>)> {
    let (least, most) = NAMES.limits.get(&format!("{part}.{way}"))?.split_first()?;
    Some((least, most.first().map(String::as_str)))
}

/// Returns our name for a choice of a type, and what it does.
pub(crate) fn choice(of: &str, name: &str) -> (String, Option<&'static str>) {
    match NAMES.choice.get(&format!("{of}::{name}")).map(|it| &it[..]) {
        Some([ours, says @ ..]) => (ours.clone(), says.first().map(String::as_str)),
        _ => (in_words(name), None),
    }
}

/// Returns the kind of file that Bevy makes a type of, and what a value names in such a file.
pub(crate) fn file(of: &str) -> Option<(FileKind, &'static str)> {
    let (kind, inside) = NAMES.file.get(of)?.split_first()?;
    let kind = match kind.as_str() {
        "picture" => FileKind::Picture,
        "sound" => FileKind::Sound,
        "font" => FileKind::Font,
        "model" => FileKind::Model,
        _ => return None,
    };
    Some((kind, inside.first().map_or("", String::as_str)))
}

/// Whether a person has nothing to do with a part, or meets it in another place of the window.
pub(crate) fn is_hidden(kind: &str) -> bool {
    // The field above the parts has the name, and the tree of the scene has the others.
    let elsewhere = [
        "bevy_ecs::name::Name",
        "bevy_ecs::hierarchy::ChildOf",
        "bevy_ecs::hierarchy::Children",
    ];
    elsewhere.contains(&kind) || NAMES.inside_bevy.contains(kind)
}

/// Returns the groups of the window "Add component", in order: the key and our name.
pub(crate) fn groups() -> impl Iterator<Item = (&'static str, &'static str)> {
    let all = NAMES.groups.iter();
    all.map(|(key, name)| (key.as_str(), name.as_str()))
}

/// Returns every part that a person adds, by its whole name in Bevy, with the usual ones of a group first.
pub(crate) fn to_add() -> impl Iterator<Item = (&'static str, &'static PartName)> {
    let all = NAMES.order.iter();
    let all = all.filter_map(|kind| Some((kind.as_str(), NAMES.part.get(kind)?)));
    all.filter(|(_, part)| part.place == "add")
}

/// Whether the 3D view can read a part of `data/bevy/parts.toml`.
pub(crate) fn is_in_view(kind: &str) -> bool {
    !NOT_IN_VIEW.contains(kind)
}

/// Returns our names of what a part brings along. What Bevy keeps for itself is not among them.
pub(crate) fn brings(kind: &str) -> Vec<&'static str> {
    let names = brought_by(kind).iter().filter_map(|one| {
        let by_last_name = || {
            let mut all = NAMES.part.iter();
            all.find(|(kind, _)| short(kind) == one)
        };
        let known = NAMES.part.get(one).or_else(|| Some(by_last_name()?.1));
        Some(known?.name.as_str())
    });
    names.collect()
}

impl PartName {
    /// Whether it belongs on a camera and does nothing on other things.
    pub(crate) fn is_for_camera(&self) -> bool {
        self.on.as_ref().is_some_and(|on| on.starts_with("camera"))
    }

    /// Says what a computer has to have, when that is more than usual.
    pub(crate) fn computer(&self) -> Option<&'static str> {
        let computer = NAMES.computer.get(self.runs_on.as_deref()?)?;
        Some(&computer.say)
    }

    /// Whether a game with it builds only after the person set up something of another maker.
    pub(crate) fn is_not_built(&self) -> bool {
        self.read.as_deref() == Some("not-built")
    }

    /// Whether the game has it only after it gets more of Bevy. The 3D view then may not know it.
    pub(crate) fn needs_more(&self) -> bool {
        !(self.needs.is_empty() && self.loader.is_empty())
    }

    /// Returns our names for the values that a person has to give first.
    pub(crate) fn to_choose(&self) -> Vec<&str> {
        let all = self.choose.iter();
        all.map(|way| {
            self.value(way)
                .map_or(way.as_str(), |(_, value)| value.name)
        })
        .collect()
    }

    /// Returns our name for a value and its place in our order.
    pub(crate) fn value(&self, way: &str) -> Option<(usize, ValueName<'_>)> {
        found(&self.first, way)
    }

    /// Returns our name for a value that stays below another one.
    pub(crate) fn below(&self, way: &str) -> Option<ValueName<'_>> {
        found(&self.below, way).map(|(_, name)| name)
    }

    /// Whether Bevy stops when this range goes down or leaves 0 to 1.
    pub(crate) fn is_share(&self, way: &str) -> bool {
        self.shares.iter().any(|known| known == way)
    }

    /// Returns our name for a value that hardly anybody needs, and what it does.
    pub(crate) fn seldom(&self, way: &str) -> Option<(&str, &str)> {
        let mut all = self.seldom.iter();
        let [_, name, says] = all.find(|[known, ..]| known == way)?;
        Some((name, says))
    }
}

fn found<'n>(all: &'n [Vec<String>], way: &str) -> Option<(usize, ValueName<'n>)> {
    all.iter()
        .enumerate()
        .find_map(|(at, value)| match &value[..] {
            [known, name, unit @ ..] if known == way => {
                let unit = unit.first().map(String::as_str);
                Some((at, ValueName { name, unit }))
            }
            _ => None,
        })
}

/// Makes words of a name in the code, such as `Leg length` of `leg_length`.
pub(crate) fn in_words(name: &str) -> String {
    let words = name.trim_matches('_').replace('_', " ");
    let mut letters = words.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

/// Returns the last name of a type, such as `Mesh3d` of `bevy_mesh::components::Mesh3d`.
pub(crate) fn short(kind: &str) -> &str {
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
    fn a_part_says_what_it_brings_and_needs() {
        let fog = "bevy_light::volumetric::FogVolume";
        assert_eq!(brings(fog), ["Shown", "Transform"]);
        // Bevy does not list this one.
        assert_eq!(brings("bevy_ui_widgets::ListBoxMultiSelect"), [""; 0]);
        let camera = part("bevy_camera_controller::free_camera::FreeCamera").unwrap();
        let wanted = super::wanted(&[camera]);
        let of: Vec<&str> = wanted.iter().map(|one| one.of).collect();
        assert_eq!(of, ["bevy", "wrensmith_loader"]);
        assert!(wanted.iter().all(|one| one.features == ["free_camera"]));
        let rays = part("bevy_solari::realtime::SolariLighting").unwrap();
        assert_eq!(rays.needs, ["bevy_solari"]);
        assert!(rays.is_for_camera() && rays.computer().is_some());
        let picture = part("bevy_light::spot_light::SpotLightTexture").unwrap();
        assert_eq!(picture.to_choose(), ["Picture"]);
    }

    #[test]
    fn a_choice_of_bevy_has_our_words() {
        let fog = "bevy_pbr::fog::FogFalloff";
        let (name, says) = choice(fog, "Linear");
        assert!(name == "Evenly" && says.is_some());
        assert_eq!(
            choice("village::Gate", "half_open"),
            ("Half open".into(), None)
        );
        let fog = part("bevy_pbr::fog::DistanceFog").unwrap();
        let start = fog.below("falloff.Linear.start").unwrap();
        assert_eq!((start.name, start.unit), ("Start", Some("m")));
    }

    #[test]
    fn a_number_of_bevy_has_its_limits() {
        let spot = "bevy_light::spot_light::SpotLight";
        assert_eq!(limits(spot, "intensity"), Some(("0.0", None)));
        assert_eq!(limits(spot, "outer_angle"), Some(("0.0", Some("1.5707"))));
        assert_eq!(limits(spot, "color"), None);
        for (name, all) in &NAMES.limits {
            let all: Vec<f64> = all.iter().map(|it| it.parse().unwrap()).collect();
            assert!(matches!(all.len(), 1 | 2) && all.is_sorted(), "{name}");
        }
    }

    #[test]
    fn every_kind_of_file_is_one_that_we_list() {
        assert_eq!(NAMES.file.len(), 5);
        for of in NAMES.file.keys() {
            assert!(file(of).is_some(), "{of}");
        }
        let scene = "bevy_world_serialization::world_asset::WorldAsset";
        assert_eq!(file(scene), Some((FileKind::Model, "#Scene0")));
        assert_eq!(file("bevy_mesh::mesh::Mesh"), None);
    }

    /// The explanations stand below the names, and one list needs rows of one height.
    #[test]
    fn all_choices_of_a_type_say_what_they_do_or_none() {
        let mut all: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for (name, words) in &NAMES.choice {
            let of = name.rsplit_once("::").unwrap().0;
            all.entry(of).or_default().insert(words.len());
        }
        let mixed: Vec<_> = all.iter().filter(|(_, long)| long.len() > 1).collect();
        assert!(mixed.is_empty(), "{mixed:?}");
    }

    /// The window "Add component" opens without an answer of the 3D view, so the words stand in the list.
    #[test]
    fn what_the_view_can_show_says_what_it_does() {
        let shown = to_add().filter(|(kind, _)| is_in_view(kind));
        let silent: Vec<_> = shown.filter(|(_, part)| part.says.is_none()).collect();
        assert!(silent.is_empty(), "{silent:?}");
        assert!(!is_in_view("bevy_ui::ui_node::Node"));
    }

    /// What a part brings along comes from the Bevy of the app.
    #[test]
    fn the_list_is_of_the_bevy_that_we_support() {
        let list = include_str!("../../../data/bevy/0.20.1.json");
        let list: serde_json::Value = serde_json::from_str(list).unwrap();
        let version = wrensmith_project::bevy::SUPPORTED.to_string();
        assert_eq!(list["bevy"], version);
        let to_add_at_all = NAMES.part.values().filter(|part| part.place == "add");
        assert_eq!(to_add().count(), to_add_at_all.count());
        let groups: BTreeSet<_> = groups().map(|(key, _)| key).collect();
        assert!(to_add().all(|(_, part)| groups.contains(part.group.as_str())));
    }

    #[test]
    fn a_name_of_the_code_becomes_words() {
        assert_eq!(in_words("leg_length"), "Leg length");
        assert_eq!(in_words("_x"), "X");
        assert_eq!(in_words(""), "");
        assert_eq!(short("a::b::Choice<c::d::Inner>"), "Choice");
    }
}
