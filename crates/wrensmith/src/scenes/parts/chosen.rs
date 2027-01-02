// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things that are selected, and what each of them can use.

use std::collections::{BTreeMap, HashSet};
use std::iter;

use gpui_kit::SharedString;
use wrensmith_link::message::{SceneText, ThingInTree, ThingNumber};
use wrensmith_scene::{is_other_scene, lacking};

use super::missing::Missing;
use super::shown;
use crate::bevy_names::PartName;
use crate::language::Text;

pub(super) const CAMERA: &str = "bevy_camera::components::Camera3d";
pub(super) const FLAT_CAMERA: &str = "bevy_camera::components::Camera2d";

/// The selected things.
#[derive(Debug, Default)]
pub(super) struct Chosen {
    /// In the order of the tree.
    things: Vec<ThingNumber>,
    /// The name of the first one.
    name: Option<SceneText>,
    /// Those with the same parts are looked at once, because there can be thousands.
    alike: Vec<Alike>,
    /// Whether the scene has cameras for 2D alone.
    pub(super) is_flat: bool,
}

/// Things with the same parts.
#[derive(Debug)]
pub(super) struct Alike {
    /// The keys of the parts that stand in the file.
    pub(super) parts: Vec<SceneText>,
    /// Whether they stand in a thing of another scene, which can have more for them.
    pub(super) is_inside: bool,
    /// Their places in the list of all.
    places: Vec<usize>,
}

impl Alike {
    /// A thing that stands for itself.
    pub(super) const fn alone(parts: Vec<SceneText>) -> Self {
        Self {
            parts,
            is_inside: false,
            places: Vec::new(),
        }
    }
}

/// How many of the selected things do not get a part.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Share {
    /// Those that have it already.
    have: usize,
    /// Those that do nothing with it, because it is for a camera.
    no_camera: usize,
}

impl Chosen {
    pub(super) fn new(tree: Vec<ThingInTree>, chosen: &HashSet<ThingNumber>) -> Self {
        let mut all = Self::default();
        let mut alike: BTreeMap<(Vec<String>, bool), Alike> = BTreeMap::new();
        let (mut has_camera, mut has_flat_camera) = (false, false);
        // For each thing that the next one can be in: whether another scene is in it or around it.
        let mut around: Vec<bool> = Vec::new();
        for one in tree {
            let (depth, info) = (usize::try_from(one.depth).unwrap_or(0), one.info);
            around.truncate(depth);
            let is_inside = around.last().is_some_and(|it| *it);
            let mut keys = info.parts.iter().map(SceneText::as_str);
            around.push(is_inside || keys.any(is_other_scene));
            has_camera |= has(&info.parts, CAMERA);
            has_flat_camera |= has(&info.parts, FLAT_CAMERA);
            if !chosen.contains(&info.thing) {
                continue;
            }
            let keys = info.parts.iter().map(|it| it.as_str().to_owned());
            let same = alike.entry((keys.collect(), is_inside));
            let same = same.or_insert_with(|| Alike {
                parts: info.parts,
                is_inside,
                places: Vec::new(),
            });
            same.places.push(all.things.len());
            if all.things.is_empty() {
                all.name = info.name;
            }
            all.things.push(info.thing);
        }
        all.alike = alike.into_values().collect();
        all.is_flat = has_flat_camera && !has_camera;
        all
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.things.is_empty()
    }

    pub(super) const fn are_several(&self) -> bool {
        self.things.len() > 1
    }

    /// Returns the things of these sets, in the order of the tree.
    fn of<'a>(&self, sets: impl Iterator<Item = &'a Alike>) -> Vec<ThingNumber> {
        let mut places: Vec<_> = sets.flat_map(|one| &one.places).copied().collect();
        places.sort_unstable();
        let things = places.into_iter().filter_map(|at| self.things.get(at));
        things.copied().collect()
    }

    /// Whether nothing of it can use this part for a camera.
    pub(super) fn has_no_camera(&self, kind: &str) -> bool {
        !self.alike.iter().any(|one| can_use(&one.parts, kind))
    }

    /// Returns the sets that get a part: those that do not have it, and for a part of a camera only cameras.
    fn sets_for(&self, kind: &str, part: &PartName) -> impl Iterator<Item = &Alike> {
        let all = self.alike.iter().filter(move |one| !has(&one.parts, kind));
        all.filter(move |one| !part.is_for_camera() || can_use(&one.parts, kind))
    }

    /// Returns the things that get a part.
    pub(super) fn getting(&self, kind: &str, part: &PartName) -> Vec<ThingNumber> {
        self.of(self.sets_for(kind, part))
    }

    /// Whether nothing gets a part.
    pub(super) fn gets_none(&self, kind: &str, part: &PartName) -> bool {
        self.sets_for(kind, part).next().is_none()
    }

    /// Says what the things that get a part need for it.
    pub(super) fn missing(&self, kind: &str, part: &PartName) -> Option<Missing> {
        let sets = self.sets_for(kind, part);
        Missing::of(kind, sets.map(|one| (self.of(iter::once(one)), one)))
    }

    /// Returns those of these things that do not have a part.
    pub(super) fn without(&self, kind: &str, of: &[ThingNumber]) -> Vec<ThingNumber> {
        let of: HashSet<_> = of.iter().copied().collect();
        let without = self.alike.iter().filter(|one| !has(&one.parts, kind));
        let mut without = self.of(without);
        without.retain(|it| of.contains(it));
        without
    }

    /// Returns how many things do not get it. When no camera is among them, the app asks for one.
    fn share(&self, kind: &str, part: &PartName) -> Share {
        let count = |is_it: &dyn Fn(&[SceneText]) -> bool| {
            let sets = self.alike.iter().filter(|one| is_it(&one.parts));
            sets.map(|one| one.places.len()).sum()
        };
        let asks_for_cameras = part.is_for_camera() && !self.has_no_camera(kind);
        Share {
            have: count(&|parts| has(parts, kind)),
            no_camera: count(&|parts| {
                asks_for_cameras && !has(parts, kind) && !can_use(parts, kind)
            }),
        }
    }

    /// Says who of them does not get a part, before it comes. One thing alone has its own words for that.
    pub(super) fn who_not(&self, kind: &str, part: &PartName) -> Option<SharedString> {
        if !self.are_several() {
            return None;
        }
        let share = self.share(kind, part);
        let lines = [
            (share.have, Text::new("add_component.have_it")),
            (share.no_camera, Text::new("add_component.no_cameras")),
        ];
        let lines = lines.into_iter().filter(|(count, _)| *count > 0);
        let lines = lines.map(|(count, words)| words.count(for_words(count), &[]));
        let lines: Vec<_> = lines.collect();
        (!lines.is_empty()).then(|| lines.join(" ").into())
    }

    /// Asks what these things should get.
    pub(super) fn asks(&self) -> SharedString {
        if self.are_several() {
            let count = for_words(self.things.len());
            return Text::new("add_component.asks_several").count(count, &[]);
        }
        match shown(self.name.as_ref()) {
            Some(name) => Text::new("add_component.asks").with(&[("name", &name)]),
            None => Text::new("add_component.asks_nameless").into(),
        }
    }
}

fn for_words(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

pub(super) fn has(parts: &[SceneText], kind: &str) -> bool {
    parts.iter().any(|part| part.as_str() == kind)
}

pub(super) fn is_camera(parts: &[SceneText]) -> bool {
    has(parts, CAMERA) || has(parts, FLAT_CAMERA)
}

/// Whether a part for a camera does something beside these. Some of them also work on a light probe.
fn can_use(parts: &[SceneText], kind: &str) -> bool {
    let all: Vec<_> = parts.iter().map(SceneText::as_str).collect();
    is_camera(parts) || lacking(kind, &all).is_none()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use wrensmith_link::message::{ThingInTree, ThingInfo, ThingNumber};

    use super::Chosen;
    use crate::bevy_names;

    const TAG: &str = "bevy_mesh::components::MeshTag";
    const MESH: &str = "bevy_mesh::components::Mesh3d";

    /// All things of a tree, each with its depth and its parts.
    fn all_of(tree: &[(u32, &[&str])]) -> Chosen {
        let rows = tree.iter().zip(1..);
        let rows = rows.map(|((depth, parts), number)| ThingInTree {
            depth: *depth,
            info: ThingInfo {
                thing: ThingNumber(number),
                name: None,
                parts: parts.iter().map(|it| (*it).into()).collect(),
                lists: Vec::new(),
            },
        });
        let rows: Vec<_> = rows.collect();
        let all = rows.iter().map(|it| it.info.thing).collect();
        Chosen::new(rows, &all)
    }

    fn says(chosen: &Chosen) -> Option<String> {
        let missing = chosen.missing(TAG, bevy_names::part(TAG).unwrap());
        missing.map(|it| it.says().to_string())
    }

    #[test]
    fn several_things_are_counted_in_the_order_of_the_tree() {
        let chosen = all_of(&[(0, &["#"]), (0, &[MESH]), (1, &["#"]), (0, &[TAG])]);
        let part = bevy_names::part(TAG).unwrap();
        assert_eq!(chosen.getting(TAG, part), [1, 2, 3].map(ThingNumber));
        let others = "Only a shape can use it, and 2 of these things are something else.";
        assert_eq!(says(&chosen).as_deref(), Some(others));
        assert_eq!(chosen.without(MESH, &[ThingNumber(1)]), [ThingNumber(1)]);
    }

    /// The other scene can have a shape there, and only Bevy reads it.
    #[test]
    fn nothing_is_said_about_a_thing_in_another_scene() {
        let scene = ":\"house.bsn\"";
        assert_eq!(says(&all_of(&[(0, &["#", scene])])), None);
        let inside = all_of(&[(0, &["#", scene]), (1, &["#"]), (2, &["#"])]);
        assert_eq!(says(&inside), None);
        assert!(says(&all_of(&[(0, &["#"]), (1, &["#"])])).is_some());
    }

    /// The window asks this for each part that it lists.
    #[test]
    fn thousands_of_things_take_no_time() {
        let plain: &[&str] = &["#", "bevy_transform::components::transform::Transform"];
        let chosen = all_of(&vec![(0, plain); 5_000]);
        let began = Instant::now();
        for (kind, part) in bevy_names::to_add() {
            assert!(!chosen.gets_none(kind, part) || part.is_for_camera());
            let _missing = chosen.missing(kind, part);
        }
        let took = began.elapsed();
        println!("every part for 5,000 things: {took:?}");
        assert!(took < Duration::from_secs(5), "{took:?}");
    }
}
