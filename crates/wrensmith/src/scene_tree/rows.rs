// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things of a scene in the order of its tree, and what each one shows.

use std::collections::{BTreeSet, HashMap, HashSet};

use gpui_kit::SharedString;
use gpui_kit::assets::IconName;
use gpui_kit::component::tree::TreeItem;
use wrensmith_link::message::{SceneText, ThingInTree, ThingNumber};
use wrensmith_project::Foreign;

use crate::language::Text;

/// The row of the scene itself.
pub(super) const SCENE: &str = "scene";

/// Parts that nearly every thing has, so they do not say what it is.
const COMMON: [&str; 3] = ["Transform", "Visibility", "Children"];

#[derive(Debug, Default, PartialEq)]
pub(super) struct Rows {
    all: Vec<ThingInTree>,
    places: HashMap<ThingNumber, usize>,
}

impl Rows {
    pub(super) fn new(all: Vec<ThingInTree>) -> Self {
        let places = all.iter().enumerate();
        let places = places.map(|(at, row)| (row.info.thing, at)).collect();
        Self { all, places }
    }

    pub(super) const fn count(&self) -> usize {
        self.all.len()
    }

    pub(super) fn has(&self, thing: ThingNumber) -> bool {
        self.places.contains_key(&thing)
    }

    fn get(&self, thing: ThingNumber) -> Option<(usize, &ThingInTree)> {
        let at = *self.places.get(&thing)?;
        Some((at, self.all.get(at)?))
    }

    /// Returns what a thing is in, from the inside to the outside.
    pub(super) fn around(&self, thing: ThingNumber) -> impl Iterator<Item = ThingNumber> {
        let found = self.get(thing);
        let (at, depth) = found.map_or((0, 0), |(at, row)| (at, row.depth));
        let before = self.all.get(..at).unwrap_or_default().iter().rev();
        let around = before.scan(depth, |depth, row| {
            let is_around = row.depth < *depth;
            let goes_on = *depth > 0;
            *depth = row.depth.min(*depth);
            goes_on.then(|| is_around.then_some(row.info.thing))
        });
        around.flatten()
    }

    /// Returns the things beside this one in the same list: the one before it and the one behind it.
    pub(super) fn beside(&self, thing: ThingNumber) -> [Option<ThingNumber>; 2] {
        let Some((at, row)) = self.get(thing) else {
            return [None, None];
        };
        let (before, behind) = self.all.split_at(at);
        let depth = row.depth;
        [
            first(before.iter().rev(), depth),
            first(behind.iter().skip(1), depth),
        ]
    }

    /// Returns the one of these things that comes behind others, or else before them. What is in the others does not count.
    pub(super) fn next_of(
        &self,
        things: &[ThingNumber],
        others: &[ThingNumber],
    ) -> Option<ThingNumber> {
        let last = others.iter().filter_map(|thing| Some(self.get(*thing)?.0));
        let last = last.max()?;
        let stays = |thing: &ThingNumber| {
            let mut way = std::iter::once(*thing).chain(self.around(*thing));
            self.has(*thing) && !way.any(|thing| others.contains(&thing))
        };
        let things = things.iter().copied().filter(stays);
        let (before, behind): (Vec<_>, Vec<_>) =
            things.partition(|thing| self.get(*thing).is_some_and(|(at, _)| at < last));
        behind.first().or(before.last()).copied()
    }

    /// Returns what a person goes on with when these things are gone: the one behind them, or else the one before them
    /// or around them. In a search it is one of those that it found.
    pub(super) fn behind_or_before(
        &self,
        things: &[ThingNumber],
        found: Option<&[ThingNumber]>,
    ) -> Option<ThingNumber> {
        let things = self.outer(things);
        if let Some(found) = found {
            return self.next_of(found, &things);
        }
        let (first, last) = (things.first()?, things.last()?);
        let [before, _] = self.beside(*first);
        let [_, behind] = self.beside(*last);
        let next = behind.or(before).or_else(|| self.around(*first).next());
        next.filter(|next| !things.contains(next))
    }

    /// Returns these things in the order of the tree, without those that are in another one of them.
    pub(super) fn outer(&self, things: &[ThingNumber]) -> Vec<ThingNumber> {
        let things: HashSet<_> = things.iter().collect();
        let mut last = None;
        let outer = self.all.iter().filter(|row| {
            if last.is_some_and(|depth| row.depth > depth) {
                return false;
            }
            let is_one = things.contains(&row.info.thing);
            last = is_one.then_some(row.depth);
            is_one
        });
        outer.map(|row| row.info.thing).collect()
    }

    /// Returns what a thing is called, or what it is when it has no name.
    pub(super) fn name(&self, thing: ThingNumber) -> SharedString {
        let found = self.get(thing);
        found.map_or_else(SharedString::default, |(_, row)| name(row))
    }

    /// Returns the name in the file, for a person who changes it.
    pub(super) fn own_name(&self, thing: ThingNumber) -> Option<&str> {
        Some(self.get(thing)?.1.info.name.as_ref()?.as_str())
    }

    pub(super) fn look(&self, thing: ThingNumber) -> Look {
        self.get(thing).map_or(Look::Thing, |(_, row)| look(row))
    }

    /// Returns the things with all of these words in their names, in the order of the tree.
    pub(super) fn find(&self, words: &str) -> Vec<ThingNumber> {
        let words = words.to_lowercase();
        let words: Vec<_> = words.split_whitespace().collect();
        let found = self.all.iter().filter(|row| {
            let name = name(row).to_lowercase();
            words.iter().all(|word| name.contains(word))
        });
        found.map(|row| row.info.thing).collect()
    }

    /// Makes the rows for GPUI Kit, with the scene around them.
    ///
    /// `label` is what a screen reader hears for a name. After a search only what it `found` is there, with everything around that, and all of it is open.
    pub(super) fn items(
        &self,
        scene: SharedString,
        open: &BTreeSet<SharedString>,
        found: Option<&[ThingNumber]>,
        label: impl Fn(ThingNumber, SharedString) -> SharedString,
    ) -> TreeItem {
        let stays = found.map(|found| {
            let around = found.iter().flat_map(|thing| self.around(*thing));
            around.chain(found.iter().copied()).collect::<HashSet<_>>()
        });
        let is_open = |id: &str| found.is_some() || open.contains(id);
        let root = TreeItem::new(SCENE, scene).folder(true);
        let mut waiting = vec![(None, root.expanded(is_open(SCENE)))];
        let rows = self.all.iter().filter(|row| {
            let stays = stays.as_ref();
            stays.is_none_or(|stays| stays.contains(&row.info.thing))
        });
        for row in rows {
            close(&mut waiting, Some(row.depth));
            let id = id(row.info.thing);
            let is_open = is_open(&id);
            let item = TreeItem::new(id, label(row.info.thing, name(row))).expanded(is_open);
            waiting.push((Some(row.depth), item));
        }
        close(&mut waiting, None);
        let root = waiting.pop();
        root.map_or_else(|| TreeItem::new(SCENE, ""), |(_, root)| root)
    }
}

/// Returns the first thing at this depth, when nothing further out comes before it.
fn first<'a>(mut rows: impl Iterator<Item = &'a ThingInTree>, depth: u32) -> Option<ThingNumber> {
    let next = rows.find(|other| other.depth <= depth)?;
    (next.depth == depth).then_some(next.info.thing)
}

/// Puts each item that is over into the one around it. Without a depth only the first one stays.
fn close(waiting: &mut Vec<(Option<u32>, TreeItem)>, depth: Option<u32>) {
    while waiting.len() > 1
        && let Some((_, item)) = waiting.pop_if(|(other, _)| depth.is_none() || *other >= depth)
    {
        if let Some((_, around)) = waiting.last_mut() {
            around.children.push(item);
        }
    }
}

pub(super) fn id(thing: ThingNumber) -> SharedString {
    thing.0.to_string().into()
}

pub(super) fn thing(id: &str) -> Option<ThingNumber> {
    id.parse().ok().map(ThingNumber)
}

/// Returns the names of the types of a thing, without the modules that they are in.
fn kinds(row: &ThingInTree) -> impl Iterator<Item = &str> {
    let keys = row.info.parts.iter().map(SceneText::as_str);
    let keys = keys.filter(|key| !key.starts_with('#'));
    keys.map(|key| {
        let key = key.split('<').next().unwrap_or(key);
        let mut names = key.rsplit("::");
        let last = names.next().unwrap_or(key);
        // A value such as `Visibility::Inherited` has its type before it.
        let is_type = |name: &&str| name.starts_with(char::is_uppercase);
        names.next().filter(is_type).unwrap_or(last)
    })
}

fn name(row: &ThingInTree) -> SharedString {
    let own = row.info.name.as_ref().map(SceneText::as_str);
    let says = own.or_else(|| kinds(row).find(|kind| !COMMON.contains(kind)));
    says.map_or_else(
        || Text::new("scene_tree.no_name").into(),
        |says| Foreign::<String>::from(says).to_string().into(),
    )
}

/// The sign before a name, by what the thing is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Look {
    Camera,
    Light,
    Sky,
    Sound,
    Picture,
    /// It does nothing but hold others, as a group does.
    Folder,
    Thing,
}

impl Look {
    pub(super) const fn icon(self) -> IconName {
        match self {
            Self::Camera => IconName::Video,
            Self::Light => IconName::Sun,
            Self::Sky => IconName::CloudSun,
            Self::Sound => IconName::Volume2,
            Self::Picture => IconName::Image,
            Self::Folder => IconName::Folder,
            Self::Thing => IconName::Box,
        }
    }
}

fn look(row: &ThingInTree) -> Look {
    let looks = kinds(row).find_map(|kind| match kind {
        "Camera" | "Camera2d" | "Camera3d" => Some(Look::Camera),
        "PointLight" | "SpotLight" | "DirectionalLight" | "RectLight" => Some(Look::Light),
        "Atmosphere" => Some(Look::Sky),
        "AudioPlayer" => Some(Look::Sound),
        "Sprite" => Some(Look::Picture),
        _ => None,
    });
    let holds_others = row.info.lists.iter().any(|list| list.things > 0);
    let is_folder = holds_others && kinds(row).all(|kind| COMMON.contains(&kind));
    looks.unwrap_or(if is_folder { Look::Folder } else { Look::Thing })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use gpui_kit::component::tree::TreeItem;
    use wrensmith_link::message::{RelatedInfo, ThingInTree, ThingInfo, ThingNumber};

    use super::{Look, Rows, SCENE, id};

    fn row(number: u64, depth: u32, name: Option<&str>, parts: &[&str]) -> ThingInTree {
        let info = ThingInfo {
            thing: ThingNumber(number),
            name: name.map(Into::into),
            parts: parts.iter().map(|part| (*part).into()).collect(),
            lists: Vec::new(),
        };
        ThingInTree { depth, info }
    }

    /// A house with a door that has a handle, and a window. Then the sun.
    fn rows() -> Rows {
        Rows::new(vec![
            row(1, 0, Some("House"), &[]),
            row(2, 1, Some("Door"), &[]),
            row(3, 2, None, &["#", "bevy_sprite::sprite::Sprite"]),
            row(4, 1, Some("Window"), &[]),
            row(
                5,
                0,
                None,
                &["bevy_light::directional_light::DirectionalLight"],
            ),
        ])
    }

    fn things(numbers: &[u64]) -> Vec<ThingNumber> {
        numbers.iter().copied().map(ThingNumber).collect()
    }

    #[test]
    fn each_thing_knows_what_is_around_and_beside_it() {
        let rows = rows();
        let around: Vec<_> = rows.around(ThingNumber(3)).collect();
        assert_eq!(around, things(&[2, 1]));
        assert_eq!(rows.beside(ThingNumber(4)), [Some(ThingNumber(2)), None]);
        assert_eq!(rows.beside(ThingNumber(1)), [None, Some(ThingNumber(5))]);
        assert_eq!(rows.beside(ThingNumber(3)), [None, None]);
        assert_eq!(rows.outer(&things(&[5, 3, 2, 9])), things(&[2, 5]));
    }

    #[test]
    fn a_row_says_what_a_thing_without_a_name_is() {
        let rows = rows();
        assert_eq!(rows.name(ThingNumber(5)), "DirectionalLight");
        assert_eq!(rows.look(ThingNumber(5)), Look::Light);
        assert_eq!(rows.look(ThingNumber(3)), Look::Picture);
        assert_eq!(rows.look(ThingNumber(1)), Look::Thing);
    }

    #[test]
    fn behind_what_is_gone_comes_the_next_one() {
        let rows = Rows::new(vec![
            row(1, 0, None, &[]),
            row(2, 1, None, &[]),
            row(3, 0, None, &[]),
            row(4, 0, None, &[]),
        ]);
        let next = |things: &[u64], found: Option<&[ThingNumber]>| {
            let things: Vec<_> = things.iter().map(|thing| ThingNumber(*thing)).collect();
            rows.behind_or_before(&things, found).map(|thing| thing.0)
        };
        assert_eq!(next(&[1, 2], None), Some(3));
        assert_eq!(next(&[4], None), Some(3));
        assert_eq!(next(&[2], None), Some(1), "the one around it");
        assert_eq!(next(&[1, 3, 4], None), None);
        // A search can still have a thing that is gone.
        assert_eq!(next(&[3], Some(&[ThingNumber(9), ThingNumber(1)])), Some(1));
    }

    #[test]
    fn what_only_holds_others_shows_as_a_folder() {
        let place = "bevy_transform::components::transform::Transform";
        let look = |parts: &[&str], things| {
            let mut group = row(1, 0, Some("Group"), parts);
            group.info.lists.push(RelatedInfo {
                relationship: "bevy_ecs::hierarchy::Children".into(),
                things,
            });
            Rows::new(vec![group]).look(ThingNumber(1))
        };
        let shown = "bevy_camera::visibility::Visibility::Inherited";
        assert_eq!(look(&["#Group", place, shown], 2), Look::Folder);
        assert_eq!(look(&["#Group", place], 0), Look::Thing);
        assert_eq!(look(&["#Group", place, "village::House"], 2), Look::Thing);
    }

    #[test]
    fn the_rows_keep_the_shape_of_the_scene() {
        fn write(item: &TreeItem) -> String {
            let inside: Vec<_> = item.children.iter().map(write).collect();
            let sign = if item.is_expanded() { "+" } else { "" };
            format!("{sign}{}({})", item.id, inside.join(" "))
        }
        let open = BTreeSet::from([SCENE.into(), id(ThingNumber(2))]);
        let root = rows().items("Island".into(), &open, None, |_, name| name);
        assert_eq!(write(&root), "+scene(1(+2(3()) 4()) 5())");
        let found = rows().find(" light d");
        assert_eq!(found, things(&[5]));
        let found = rows().find("SPRITE");
        let root = rows().items("Island".into(), &open, Some(&found), |_, name| name);
        assert_eq!(write(&root), "+scene(+1(+2(+3())))");
    }
}
