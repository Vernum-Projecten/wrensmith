// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The names of a scene and what points to them, so that an edit does not look for them in the whole scene.
//!
//! The first edit that asks goes through the scene once. From then on each change brings this along.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use wrensmith_bsn::{Fields, Limits, PartKind, Value, ValueKind, read_part};

use super::change::Change;
use super::tree::{Kind, ListId, Part, ThingId, Tree};
use super::view::name_in;

/// How often each thing has something. Nothing in it is zero.
type Uses = HashMap<String, BTreeMap<ThingId, usize>>;

/// The names behind `#`, and the values that point to them, of all things in the scene now.
#[derive(Debug, Default)]
pub(crate) struct Known {
    things: Uses,
    pointers: Uses,
    /// All of these names.
    taken: Numbers,
}

/// The numbers at the end of names, for each start of a name: 2 to 4 for `Door2`, `Door3` and `Door4`.
#[derive(Debug, Default)]
pub(crate) struct Numbers(HashMap<String, BTreeMap<u64, u64>>);

fn stem_of(name: &str) -> &str {
    let stem = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
    if stem.is_empty() { name } else { stem }
}

/// Splits a name with a number that somebody could count to. `Door007` is none.
fn split(name: &str) -> Option<(&str, u64)> {
    let stem = stem_of(name);
    let end = name.strip_prefix(stem)?;
    let number: u64 = end.parse().ok()?;
    (number.to_string() == end).then_some((stem, number))
}

impl Numbers {
    pub(crate) fn add(&mut self, name: &str) {
        let Some((stem, number)) = split(name) else {
            return;
        };
        if self.behind(stem, number) != number {
            return;
        }
        let rows = self.0.entry(stem.to_owned()).or_default();
        // It joins the row before it and the one behind it.
        let before = rows.range(..number).next_back();
        let before = before.filter(|(_, last)| last.saturating_add(1) == number);
        let first = before.map_or(number, |(first, _)| *first);
        let behind = number.checked_add(1).and_then(|next| rows.remove(&next));
        rows.insert(first, behind.unwrap_or(number));
    }

    fn remove(&mut self, name: &str) {
        let Some((stem, number)) = split(name) else {
            return;
        };
        let Some(rows) = self.0.get_mut(stem) else {
            return;
        };
        let row = rows.range(..=number).next_back();
        let Some((first, last)) = row.map(|(first, last)| (*first, *last)) else {
            return;
        };
        if last < number {
            return;
        }
        rows.remove(&first);
        if let Some(before) = number.checked_sub(1).filter(|before| first <= *before) {
            rows.insert(first, before);
        }
        if let Some(behind) = number.checked_add(1).filter(|behind| *behind <= last) {
            rows.insert(behind, last);
        }
        if rows.is_empty() {
            self.0.remove(stem);
        }
    }

    /// Returns this number when it is free, or the first one behind its row.
    fn behind(&self, stem: &str, number: u64) -> u64 {
        let rows = self.0.get(stem);
        let row = rows.and_then(|rows| rows.range(..=number).next_back());
        let row = row.filter(|(_, last)| **last >= number);
        row.map_or(number, |(_, last)| last.saturating_add(1))
    }
}

/// Whether something comes to the scene or goes.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Way {
    Comes,
    Goes,
}

impl Known {
    fn of(tree: &Tree) -> Self {
        let mut known = Self::default();
        for thing in tree.all_of(tree.top) {
            known.count_parts(tree, thing, .., Way::Comes);
        }
        known
    }

    /// Whether this is what somebody finds who goes through the scene now.
    #[cfg(test)]
    pub(crate) fn is_true(&self, tree: &Tree) -> bool {
        let now = Self::of(tree);
        (&self.things, &self.pointers, &self.taken.0) == (&now.things, &now.pointers, &now.taken.0)
    }

    /// Whether a thing has this name behind `#`.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.things.contains_key(name)
    }

    /// Finds another thing with this name behind `#`.
    pub(crate) fn other_with(&self, thing: ThingId, name: &str) -> Option<ThingId> {
        let mut things = self.things.get(name)?.keys().copied();
        things.find(|other| *other != thing)
    }

    /// Whether a value points to this name, also when no thing has it.
    pub(crate) fn is_pointed_to(&self, name: &str) -> bool {
        self.pointers.contains_key(name)
    }

    /// Returns the things with values that point to this name.
    pub(crate) fn that_point_to(&self, name: &str) -> Vec<ThingId> {
        let things = self.pointers.get(name).into_iter();
        things.flat_map(BTreeMap::keys).copied().collect()
    }

    /// Counts on from a name to one that is free: `Door`, `Door2`, `Door3`. `others` are taken too.
    pub(crate) fn free_name(&self, name: &str, others: &Numbers) -> String {
        let stem = stem_of(name);
        let number = name.strip_prefix(stem).and_then(|end| end.parse().ok());
        let number: u64 = number.unwrap_or(1);
        let mut free = number.saturating_add(1);
        loop {
            looked_at(1);
            let next = others.behind(stem, self.taken.behind(stem, free));
            if next == free {
                return format!("{stem}{free}");
            }
            free = next;
        }
    }

    /// Counts what a change takes out of the scene, or puts into it. `change` is the one that comes, or the
    /// opposite of the one that was made.
    fn count(&mut self, tree: &Tree, change: &Change, way: Way) {
        match change {
            Change::Parts {
                thing,
                at,
                take,
                put,
            } if tree.is_here(*thing) => {
                self.count_parts(tree, *thing, *at..at.saturating_add(*take), way);
                // What is in a list that stays is the same.
                let stay: BTreeSet<ListId> = put.iter().filter_map(Part::list).collect();
                let parts = tree.things.get(thing).map(|thing| &thing.parts);
                let parts = parts.and_then(|parts| parts.get(*at..at.saturating_add(*take)));
                let lists = parts.into_iter().flatten().filter_map(Part::list);
                for list in lists.filter(|list| !stay.contains(list)) {
                    for thing in tree.all_of(list) {
                        self.count_parts(tree, thing, .., way);
                    }
                }
            }
            Change::Unlink { thing } if tree.is_here(*thing) => {
                for thing in tree.with_all_in_it(*thing) {
                    self.count_parts(tree, thing, .., way);
                }
            }
            _ => {}
        }
    }

    fn note_number(&mut self, name: &str) {
        if self.has(name) || self.is_pointed_to(name) {
            self.taken.add(name);
        } else {
            self.taken.remove(name);
        }
    }

    fn count_parts(
        &mut self,
        tree: &Tree,
        thing: ThingId,
        parts: impl std::slice::SliceIndex<[Part], Output = [Part]>,
        way: Way,
    ) {
        let found = tree.things.get(&thing).map(|thing| &thing.parts);
        for part in found.and_then(|all| all.get(parts)).into_iter().flatten() {
            looked_at(1);
            if let Kind::Name = part.kind
                && let Some(name) = name_in(part)
            {
                add(&mut self.things, &name, thing, way);
                self.note_number(&name);
            }
            for (name, _) in pointers_in(part) {
                add(&mut self.pointers, &name, thing, way);
                self.note_number(&name);
            }
        }
    }
}

fn add(uses: &mut Uses, name: &str, thing: ThingId, way: Way) {
    if way == Way::Comes {
        let things = uses.entry(name.to_owned()).or_default();
        let times = things.entry(thing).or_default();
        *times = times.saturating_add(1);
        return;
    }
    let Some(things) = uses.get_mut(name) else {
        return;
    };
    if let Some(times) = things.get_mut(&thing) {
        *times = times.saturating_sub(1);
        if *times == 0 {
            things.remove(&thing);
        }
    }
    if things.is_empty() {
        uses.remove(name);
    }
}

impl Tree {
    /// Returns the names of the scene, and learns them when nobody asked before.
    pub(crate) fn names(&mut self) -> &mut Known {
        let known = self.known.take().unwrap_or_else(|| Known::of(self));
        self.known.insert(known)
    }

    /// Notes what a change is about to take away.
    pub(super) fn names_go(&mut self, change: &Change) {
        if let Some(mut known) = self.known.take() {
            known.count(self, change, Way::Goes);
            self.known = Some(known);
        }
    }

    /// Notes what a change brought. `back` is its opposite.
    pub(super) fn names_come(&mut self, back: &Change) {
        if let Some(mut known) = self.known.take() {
            known.count(self, back, Way::Comes);
            self.known = Some(known);
        }
    }
}

/// Finds the values in a part that point to a thing by its name.
pub(crate) fn pointers_in(part: &Part) -> Vec<(String, Range<usize>)> {
    if matches!(part.kind, Kind::Name | Kind::List(_)) || !part.core().contains('#') {
        return Vec::new();
    }
    let part = read_part(part.core(), Limits::default());
    part.map(|part| pointers(&part)).unwrap_or_default()
}

/// Finds the values that point to a thing by its name in a part that was read.
pub(crate) fn pointers(part: &wrensmith_bsn::Part<'_>) -> Vec<(String, Range<usize>)> {
    let (PartKind::Component { fields, .. }
    | PartKind::Template { fields, .. }
    | PartKind::TemplateValue { fields, .. }) = &part.kind
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut waiting: Vec<&Value<'_>> = values_of(fields);
    while let Some(value) = waiting.pop() {
        match &value.kind {
            ValueKind::Reference(name) => {
                let end = value.start.saturating_add(value.text.len());
                let start = end.saturating_sub(name.len());
                found.push(((*name).to_owned(), start..end));
            }
            ValueKind::Type { fields, .. } => waiting.extend(values_of(fields)),
            ValueKind::Tuple { values, .. } => {
                waiting.extend(values.iter().map(|value| &value.value));
            }
            ValueKind::Range { from, to, .. } => waiting.extend([&**from, &**to]),
            _ => {}
        }
    }
    found
}

fn values_of<'v, 't>(fields: &'v Fields<'t>) -> Vec<&'v Value<'t>> {
    match fields {
        Fields::None => Vec::new(),
        Fields::Named { values, .. } => values.iter().map(|value| &value.value).collect(),
        Fields::Listed { values, .. } => values.iter().map(|value| &value.value).collect(),
    }
}

/// Counts the parts and names that are looked at. Outside of tests it does nothing.
fn looked_at(count: usize) {
    #[cfg(test)]
    work::COUNT.set(work::COUNT.get().saturating_add(count));
    #[cfg(not(test))]
    let _: usize = count;
}

/// A test holds that the work grows with what an edit changes. Seconds would depend on the computer.
#[cfg(test)]
mod work {
    use std::cell::Cell;

    thread_local! {
        pub(super) static COUNT: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn of<T>(what: impl FnOnce() -> T) -> (T, usize) {
        COUNT.set(0);
        let answer = what();
        (answer, COUNT.get())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::{Author, Command, Edit, Holder, OpenScene, Place};

    #[test]
    fn a_free_name_counts_on() {
        let (known, mut others) = (Known::default(), Numbers::default());
        for name in ["Door", "Door2", "A9", "Door007", "Door5", "Door4"] {
            others.add(name);
        }
        let free = |name| known.free_name(name, &others);
        assert_eq!(free("Door"), "Door3");
        assert_eq!(free("Door2"), "Door3");
        assert_eq!(free("Door3"), "Door6");
        assert_eq!(free("Door6"), "Door7");
        assert_eq!(free("A9"), "A10");
        assert_eq!(free("Tür"), "Tür2");
    }

    proptest! {
        /// Rows of numbers give what somebody finds who tries one number after the other.
        #[test]
        fn rows_of_numbers_know_what_is_free(steps in prop::collection::vec((any::<bool>(), 0_u64..12), 0..40)) {
            let (mut rows, mut all) = (Numbers::default(), BTreeSet::new());
            for (comes, number) in steps {
                let name = format!("A{number}");
                if comes {
                    rows.add(&name);
                    all.insert(number);
                } else {
                    rows.remove(&name);
                    all.remove(&number);
                }
                for from in 0..14 {
                    let free = (from..=14).find(|number| !all.contains(number)).unwrap();
                    prop_assert_eq!(rows.behind("A", from), free);
                }
            }
        }
    }

    fn scene(names: impl Iterator<Item = String>) -> String {
        let things = names.map(|name| format!("#{name} Next {{ to: #Middle }}"));
        things.collect::<Vec<_>>().join("\n--\n")
    }

    /// Runs an edit once, for a scene that knows its names. Returns the work of the edit alone.
    fn work_of(scene: &mut OpenScene, edits: Vec<Edit>) -> usize {
        scene.document.tree.names();
        let command = Command::new(Author::Person, edits);
        let (done, work) = work::of(|| scene.run(&command));
        assert_ne!(done.unwrap().step, None);
        work
    }

    /// Checks that the scene knows its names, and returns them.
    fn names_of(scene: &OpenScene) -> Vec<String> {
        let known = scene.document.tree.known.as_ref().unwrap();
        assert!(known.is_true(&scene.document.tree), "{known:?}");
        let mut names: Vec<_> = known.things.iter().collect();
        names.sort_unstable();
        let names = names.into_iter().flat_map(|(name, things)| {
            let times = things.values().sum();
            std::iter::repeat_n(name.clone(), times)
        });
        names.collect()
    }

    #[test]
    fn things_that_come_together_get_names_of_their_own() {
        let mut open = OpenScene::from_file("#Door").unwrap();
        let things = "#Door -- #Door -- #Door3 -- #Door".to_owned();
        let place = Place::LastIn(Holder::Top);
        work_of(&mut open, vec![Edit::Paste { place, things }]);
        assert_eq!(
            names_of(&open),
            ["Door", "Door2", "Door3", "Door4", "Door5"]
        );
        let things = open.document().all_things();
        work_of(&mut open, vec![Edit::Duplicate { things }]);
        let mut names = names_of(&open);
        names.dedup();
        assert_eq!(names.len(), 10);
    }

    #[test]
    fn everything_that_points_to_a_thing_follows_its_new_name() {
        let text = "#Door Next { to: #Door } -- A(#Door, 1, #Door) B(#Door) -- A(#Wall) C(#Door)";
        let mut open = OpenScene::from_file(text).unwrap();
        let thing = open.document().all_things()[0];
        let name = Some("Gate".to_owned());
        work_of(&mut open, vec![Edit::Rename { thing, name }]);
        assert_eq!(open.document().write(), text.replace("Door", "Gate"));
        names_of(&open);
    }

    /// A thing leaves one that is gone already, so undo first puts it into something that is not in the scene.
    #[test]
    fn a_thing_that_leaves_one_that_is_gone_counts_once() {
        let before = "#Keep Children [ #One ] -- #Goes Children [ #In Next { to: #One } ]";
        let mut open = OpenScene::from_file(before).unwrap();
        open.document.tree.names();
        open.read_again_over_edits("#Keep Children [ #One -- #In Next { to: #One } ]")
            .unwrap();
        assert_eq!(names_of(&open), ["In", "Keep", "One"]);
        open.undo().unwrap();
        assert_eq!(open.document().write(), before);
        assert_eq!(names_of(&open), ["Goes", "In", "Keep", "One"]);
        open.redo().unwrap();
        assert_eq!(names_of(&open), ["In", "Keep", "One"]);
    }

    /// Each thing has a change on both sides of its list, and everything else is in that list.
    #[test]
    fn a_list_that_stays_is_not_counted_again() {
        let nested = |value: u32| {
            let inside = (0..60).fold(String::new(), |inside, at| {
                format!("#Thing{at} A({value}) Children [ {inside} ] B({value})")
            });
            format!("#Top Children [ {inside} ]")
        };
        let mut open = OpenScene::from_file(&nested(1)).unwrap();
        open.document.tree.names();
        let (done, work) = work::of(|| open.read_again_over_edits(&nested(2)));
        done.unwrap();
        // Three parts of each thing go, and three come.
        assert!(work <= 60 * 6, "{work}");
        names_of(&open);
    }

    #[test]
    fn the_work_grows_with_what_an_edit_changes() {
        for count in [100, 1_000, 4_000] {
            let numbered = scene((0..count).map(|at| format!("Door{at}")));
            let same = scene((0..count).map(|_| "Door".to_owned()));
            let mut open = OpenScene::from_file(&numbered).unwrap();
            let all = open.document().all_things();
            // Each thing has two parts, and it has to find a name.
            let most = count * 12 + 50;
            for _ in 0..2 {
                let things = all.clone();
                let work = work_of(&mut open, vec![Edit::Duplicate { things }]);
                assert!(work <= most, "{work} for {count} copies");
                let place = Place::LastIn(Holder::Top);
                let things = same.clone();
                let work = work_of(&mut open, vec![Edit::Paste { place, things }]);
                assert!(work <= most, "{work} for {count} with one name");
            }
            // In a scene of any size this is the same.
            let rename = |thing: &ThingId| Edit::Rename {
                thing: *thing,
                name: Some(format!("Gate{thing}")),
            };
            let work = work_of(&mut open, all.iter().take(50).map(rename).collect());
            assert!(work <= 1_000, "{work} for 50 names in {count}");
            let things = vec![all[50]];
            let work = work_of(&mut open, vec![Edit::Duplicate { things }]);
            assert!(work <= 50, "{work} for one copy in {count}");
            let (_, work) = work::of(|| open.undo().unwrap());
            assert!(work <= 50, "{work} for undo in {count}");
        }
    }
}
