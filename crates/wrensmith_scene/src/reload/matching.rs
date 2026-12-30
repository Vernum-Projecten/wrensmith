// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finding the same thing in two versions of a scene.
//!
//! Bevy has no identity in the text of a scene, so this goes by what a person sees: the contents,
//! the name, the kinds of its parts and the place.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use crate::document::{ListId, Part, ThingId, ThingView, Tree};

/// The things and lists of the new version, each with the one of the old version.
#[derive(Default)]
pub(super) struct Pairs {
    pub(super) things: BTreeMap<ThingId, ThingId>,
    pub(super) lists: BTreeMap<ListId, ListId>,
    /// The things of the old version that have a pair.
    taken: BTreeSet<ThingId>,
}

impl Pairs {
    /// Notes a pair, unless one of the two has another one already.
    fn add(&mut self, from: ThingId, to: ThingId) -> bool {
        let is_free = !self.taken.contains(&from) && !self.things.contains_key(&to);
        if is_free {
            self.taken.insert(from);
            self.things.insert(to, from);
        }
        is_free
    }
}

/// What is known about a thing without its place.
struct Look {
    /// The thing and everything in it, without space and comments.
    contents: u64,
    name: Option<String>,
    /// The kinds of its parts, without their values.
    kinds: u64,
}

struct Side<'a> {
    tree: &'a Tree,
    looks: BTreeMap<ThingId, Look>,
}

impl<'a> Side<'a> {
    fn new(tree: &'a Tree) -> Self {
        let mut looks: BTreeMap<ThingId, Look> = BTreeMap::new();
        // Those inside come first, because a thing looks like what is in it.
        for id in tree.all_of(tree.top).into_iter().rev() {
            let Some(view) = ThingView::new(tree, id) else {
                continue;
            };
            let (mut contents, mut kinds) = (DefaultHasher::new(), DefaultHasher::new());
            let parts = tree.things.get(&id).map_or(&[][..], |thing| &thing.parts);
            for part in parts {
                part.core().hash(&mut contents);
                kind_of(part).hash(&mut kinds);
                if let Some(list) = part.list() {
                    for thing in tree.children(list) {
                        let look = looks.get(&thing).map(|look| look.contents);
                        look.hash(&mut contents);
                    }
                    0xff_u8.hash(&mut contents);
                }
            }
            let look = Look {
                contents: contents.finish(),
                name: view.name().map(wrensmith_project::Foreign::into_raw),
                kinds: kinds.finish(),
            };
            looks.insert(id, look);
        }
        Self { tree, looks }
    }

    fn key<K>(&self, thing: ThingId, key: impl Fn(&Look) -> Option<K>) -> Option<K> {
        self.looks.get(&thing).and_then(key)
    }
}

/// Returns the start of a part up to its values. A name is the same kind as another name.
fn kind_of(part: &Part) -> &str {
    let core = part.core();
    let end = core.find(['{', '(', '#', '"']).unwrap_or(core.len());
    core.get(..end).unwrap_or_default().trim_end()
}

pub(super) fn find(old: &Tree, new: &Tree) -> Pairs {
    let (old, new) = (Side::new(old), Side::new(new));
    let mut pairs = Pairs::default();
    let mut lists = vec![(old.tree.top, new.tree.top)];
    pair_lists(&old, &new, &mut lists, &mut pairs);
    // What is left may have moved to another thing.
    let mut from = old.tree.all_of(old.tree.top);
    from.retain(|thing| !pairs.taken.contains(thing));
    let mut to = new.tree.all_of(new.tree.top);
    to.retain(|thing| !pairs.things.contains_key(thing));
    let contents = |look: &Look| Some((look.contents, look.name.clone()));
    let mut found = take_pairs(&old, &new, &mut from, &mut to, &contents, true);
    let name = |look: &Look| look.name.clone();
    found.extend(take_pairs(&old, &new, &mut from, &mut to, &name, true));
    for (from, to) in found {
        // An outer pair may have brought this one along.
        if pairs.add(from, to) {
            pair_parts(&old, &new, from, to, &mut lists);
            pair_lists(&old, &new, &mut lists, &mut pairs);
        }
    }
    pairs
}

/// Pairs the things of lists that belong together, and then what is in them.
fn pair_lists(
    old: &Side<'_>,
    new: &Side<'_>,
    lists: &mut Vec<(ListId, ListId)>,
    pairs: &mut Pairs,
) {
    while let Some((from, to)) = lists.pop() {
        pairs.lists.insert(to, from);
        let mut from: Vec<ThingId> = old.tree.children(from).collect();
        let mut to: Vec<ThingId> = new.tree.children(to).collect();
        from.retain(|thing| !pairs.taken.contains(thing));
        to.retain(|thing| !pairs.things.contains_key(thing));
        let contents = |look: &Look| Some((look.contents, look.name.clone()));
        let mut found = take_pairs(old, new, &mut from, &mut to, &contents, false);
        let name = |look: &Look| look.name.clone();
        found.extend(take_pairs(old, new, &mut from, &mut to, &name, false));
        let kinds = |look: &Look| Some(look.kinds);
        found.extend(take_pairs(old, new, &mut from, &mut to, &kinds, false));
        for (from, to) in found {
            if pairs.add(from, to) {
                pair_parts(old, new, from, to, lists);
            }
        }
    }
}

/// Notes the lists of two things for the same relationship.
fn pair_parts(
    old: &Side<'_>,
    new: &Side<'_>,
    from: ThingId,
    to: ThingId,
    lists: &mut Vec<(ListId, ListId)>,
) {
    let of = |side: &Side<'_>, thing: ThingId| -> Vec<(String, ListId)> {
        let parts = side.tree.things.get(&thing).map(|thing| &thing.parts);
        let parts = parts.into_iter().flatten();
        parts
            .filter_map(|part| Some((part.key(), part.list()?)))
            .collect()
    };
    let mut from = of(old, from);
    for (key, to) in of(new, to) {
        if let Some(at) = from.iter().position(|(other, _)| *other == key) {
            lists.push((from.remove(at).1, to));
        }
    }
}

/// Pairs what has the same key, in the order of the file, and leaves the others.
///
/// With `only_single`, a key counts when one thing on each side has it.
fn take_pairs<K: Ord>(
    old: &Side<'_>,
    new: &Side<'_>,
    from: &mut Vec<ThingId>,
    to: &mut Vec<ThingId>,
    key: &impl Fn(&Look) -> Option<K>,
    only_single: bool,
) -> Vec<(ThingId, ThingId)> {
    let mut waiting: BTreeMap<K, (VecDeque<ThingId>, usize)> = BTreeMap::new();
    for thing in from.iter() {
        if let Some(key) = old.key(*thing, key) {
            waiting.entry(key).or_default().0.push_back(*thing);
        }
    }
    for thing in to.iter() {
        if let Some((_, count)) = new.key(*thing, key).and_then(|key| waiting.get_mut(&key)) {
            *count = count.saturating_add(1);
        }
    }
    if only_single {
        waiting.retain(|_, (things, count)| things.len() == 1 && *count == 1);
    }
    let mut found = Vec::new();
    to.retain(|thing| {
        let waiting = new.key(*thing, key).and_then(|key| waiting.get_mut(&key));
        let Some(from) = waiting.and_then(|(things, _)| things.pop_front()) else {
            return true;
        };
        found.push((from, *thing));
        false
    });
    let taken: BTreeSet<ThingId> = found.iter().map(|(from, _)| *from).collect();
    from.retain(|thing| !taken.contains(thing));
    found
}
