// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finding the same thing in two versions of a scene.
//!
//! Bevy has no identity in the text of a scene, so this goes by what a person sees: the contents,
//! the name, the kinds of its parts and the place.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use crate::document::{Kind, ListId, Part, ThingId, ThingView, Tree, is_name_part, pointers_in};
use crate::edit::replace_all;

/// The things and lists of the new version, each with the one of the old version.
#[derive(Default)]
pub(super) struct Pairs {
    pub(super) things: BTreeMap<ThingId, ThingId>,
    pub(super) lists: BTreeMap<ListId, ListId>,
    /// The things of the old version that have a pair.
    taken: BTreeSet<ThingId>,
}

impl Pairs {
    /// Takes the things that are known to be the same, and finds their lists.
    pub(super) fn known(old: &Tree, new: &Tree, things: BTreeMap<ThingId, ThingId>) -> Self {
        let mut found = Vec::new();
        for (to, from) in &things {
            pair_parts(old, new, *from, *to, &mut found);
        }
        Self {
            lists: found.into_iter().map(|(from, to)| (to, from)).collect(),
            taken: things.values().copied().collect(),
            things,
        }
    }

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
    /// The same without any name of a thing, also in values that point to one. A thing that only got another name keeps
    /// this, also when something in it points to it or got another name too.
    without_names: u64,
    /// The same, but the things in it have their names.
    without_own_name: u64,
    /// That with its own name too.
    shape: u64,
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
            let mut without_names = DefaultHasher::new();
            let (mut without_own_name, mut shape) = (DefaultHasher::new(), DefaultHasher::new());
            let parts = tree.things.get(&id).map_or(&[][..], |thing| &thing.parts);
            for part in parts {
                part.core().hash(&mut contents);
                if matches!(part.kind, Kind::Name) || is_name_part(part) {
                    part.core().hash(&mut shape);
                } else {
                    let text = without_pointers(part);
                    text.hash(&mut without_names);
                    text.hash(&mut without_own_name);
                }
                kind_of(part).hash(&mut kinds);
                if let Some(list) = part.list() {
                    for thing in tree.children(list) {
                        let look = looks.get(&thing);
                        look.map(|look| look.contents).hash(&mut contents);
                        look.map(|look| look.without_names).hash(&mut without_names);
                        look.map(|look| look.shape).hash(&mut without_own_name);
                    }
                    0xff_u8.hash(&mut contents);
                    0xff_u8.hash(&mut without_names);
                    0xff_u8.hash(&mut without_own_name);
                }
            }
            let without_own_name = without_own_name.finish();
            without_own_name.hash(&mut shape);
            let look = Look {
                contents: contents.finish(),
                without_names: without_names.finish(),
                without_own_name,
                shape: shape.finish(),
                name: view.name().map(wrensmith_place::Foreign::into_raw),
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

/// How sure it has to be that two things are the same.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Sure {
    /// A thing that only looks alike takes the place of another one. That is fine where nothing is at stake but what is
    /// selected.
    Roughly,
    /// Work on the one goes to the other. So a thing with another name is the same only when nothing else about it
    /// changed, and one that could be two is neither.
    Certainly,
}

pub(super) fn find(old: &Tree, new: &Tree, sure: Sure) -> Pairs {
    let (old, new) = (Side::new(old), Side::new(new));
    let mut pairs = Pairs::default();
    let mut lists = vec![(old.tree.top, new.tree.top)];
    if sure == Sure::Certainly {
        // One that did not change is the same wherever it went, also when another one has its name there.
        let mut from = old.tree.all_of(old.tree.top);
        let mut to = new.tree.all_of(new.tree.top);
        let contents = |look: &Look| Some((look.contents, look.name.clone()));
        for (from, to) in take_pairs(&old, &new, &mut from, &mut to, &contents, Count::One) {
            if pairs.add(from, to) {
                pair_parts(old.tree, new.tree, from, to, &mut lists);
            }
        }
    }
    pair_lists(&old, &new, sure, &mut lists, &mut pairs);
    // What is left may have moved to another thing.
    let mut from = old.tree.all_of(old.tree.top);
    from.retain(|thing| !pairs.taken.contains(thing));
    let mut to = new.tree.all_of(new.tree.top);
    to.retain(|thing| !pairs.things.contains_key(thing));
    let contents = |look: &Look| Some((look.contents, look.name.clone()));
    let mut found = take_pairs(&old, &new, &mut from, &mut to, &contents, Count::One);
    let name = |look: &Look| look.name.clone();
    found.extend(take_pairs(
        &old,
        &new,
        &mut from,
        &mut to,
        &name,
        Count::One,
    ));
    if sure == Sure::Certainly {
        found.extend(pair_renamed(&old, &new, &mut from, &mut to));
    }
    for (from, to) in found {
        // An outer pair may have brought this one along.
        if pairs.add(from, to) {
            pair_parts(old.tree, new.tree, from, to, &mut lists);
            pair_lists(&old, &new, sure, &mut lists, &mut pairs);
        }
    }
    pairs
}

/// Pairs the things of lists that belong together, and then what is in them.
fn pair_lists(
    old: &Side<'_>,
    new: &Side<'_>,
    sure: Sure,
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
        let mut found = take_pairs(old, new, &mut from, &mut to, &contents, Count::Any);
        let name = |look: &Look| look.name.clone();
        let count = match sure {
            Sure::Roughly => Count::Any,
            Sure::Certainly => Count::Same,
        };
        found.extend(take_pairs(old, new, &mut from, &mut to, &name, count));
        if sure == Sure::Certainly {
            found.extend(pair_renamed(old, new, &mut from, &mut to));
        }
        found.extend(match sure {
            Sure::Roughly => {
                let kinds = |look: &Look| Some(look.kinds);
                take_pairs(old, new, &mut from, &mut to, &kinds, count)
            }
            Sure::Certainly => pair_nameless(old, new, &from, &to),
        });
        for (from, to) in found {
            if pairs.add(from, to) {
                pair_parts(old.tree, new.tree, from, to, lists);
            }
        }
    }
}

/// Notes the lists of two things for the same relationship.
fn pair_parts(
    old: &Tree,
    new: &Tree,
    from: ThingId,
    to: ThingId,
    lists: &mut Vec<(ListId, ListId)>,
) {
    let of = |tree: &Tree, thing: ThingId| -> Vec<(String, ListId)> {
        let parts = tree.things.get(&thing).map(|thing| &thing.parts);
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

/// Pairs the things that only got another name, where one on each side fits. Those whose inside kept its names come first.
fn pair_renamed(
    old: &Side<'_>,
    new: &Side<'_>,
    from: &mut Vec<ThingId>,
    to: &mut Vec<ThingId>,
) -> Vec<(ThingId, ThingId)> {
    let own = |look: &Look| Some(look.without_own_name);
    let mut found = take_pairs(old, new, from, to, &own, Count::One);
    let all = |look: &Look| Some(look.without_names);
    found.extend(take_pairs(old, new, from, to, &all, Count::One));
    found
}

/// Returns the text of a part without the names of the things that its values point to, because those can have another name.
fn without_pointers(part: &Part) -> String {
    let places = pointers_in(part).into_iter();
    let places = places.map(|(_, place)| (place, String::new()));
    replace_all(part.core(), places.collect())
}

/// The most pairs of things without a name that are compared in one list.
const MOST_NAMELESS: usize = 250_000;

/// Pairs the things without a name of which at most one part that is no list changed. One that could be two is neither,
/// because there is nothing better to know it by.
fn pair_nameless(
    old: &Side<'_>,
    new: &Side<'_>,
    from: &[ThingId],
    to: &[ThingId],
) -> Vec<(ThingId, ThingId)> {
    let parts = |side: &Side<'_>, things: &[ThingId]| -> Vec<(ThingId, Vec<String>)> {
        let nameless = things.iter().filter(|thing| {
            let look = side.looks.get(*thing);
            look.is_some_and(|look| look.name.is_none())
        });
        let parts = nameless.map(|thing| {
            let parts = side
                .tree
                .things
                .get(thing)
                .into_iter()
                .flat_map(|thing| &thing.parts);
            let parts = parts.filter(|part| part.list().is_none());
            (*thing, parts.map(without_pointers).collect())
        });
        parts.collect()
    };
    let (mut from, mut to) = (parts(old, from), parts(new, to));
    let mut found = Vec::new();
    if from.len().saturating_mul(to.len()) > MOST_NAMELESS {
        return found;
    }
    let others = |these: &[String], those: &[String]| {
        these.iter().filter(|part| !those.contains(part)).count()
    };
    for most in 0..=1 {
        let is_like =
            |one: &[String], two: &[String]| others(one, two) <= most && others(two, one) <= most;
        let single = |own: &[String], all: &[(ThingId, Vec<String>)]| {
            let mut like = all.iter().filter(|(_, parts)| is_like(own, parts));
            like.next()
                .filter(|_| like.next().is_none())
                .map(|(thing, _)| *thing)
        };
        let pairs = from.iter().filter_map(|(thing, own)| {
            let other = single(own, &to)?;
            let (_, parts) = to.iter().find(|(to, _)| *to == other)?;
            (single(parts, &from)? == *thing).then_some((*thing, other))
        });
        let pairs: Vec<(ThingId, ThingId)> = pairs.collect();
        from.retain(|(thing, _)| !pairs.iter().any(|(from, _)| from == thing));
        to.retain(|(thing, _)| !pairs.iter().any(|(_, to)| to == thing));
        found.extend(pairs);
    }
    found
}

#[derive(Clone, Copy, Debug)]
enum Count {
    Any,
    /// As many on both sides.
    Same,
    One,
}

/// Pairs what has the same key, in the order of the file, and leaves the others.
///
/// `count` says how many things on each side may have a key.
fn take_pairs<K: Ord>(
    old: &Side<'_>,
    new: &Side<'_>,
    from: &mut Vec<ThingId>,
    to: &mut Vec<ThingId>,
    key: &impl Fn(&Look) -> Option<K>,
    count: Count,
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
    waiting.retain(|_, (things, others)| match count {
        Count::Any => true,
        Count::Same => things.len() == *others,
        Count::One => things.len() == 1 && *others == 1,
    });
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
