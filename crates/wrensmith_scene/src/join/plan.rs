// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What happens with each thing when the changes of both come together.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher as _};

use super::changes::{PartChange, What, of_parts};
use super::values::{Three, plain};
use super::version::{Row, Spot, Version, Written, comments_in, rows_in};
use super::{Choices, Side, Topic};
use crate::document::ThingId;
use crate::reload::longest_rise;

/// Something that both changed in another way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Open {
    pub(super) chosen: Option<Side>,
    /// What tells these contents from others.
    pub(super) seen: u64,
    /// See [`Clash::not_found_with`](super::Clash::not_found_with).
    pub(super) not_found_with: Option<Side>,
}

/// What the joined scene has.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// What is different about the parts of the things that were in the common start.
    pub(super) changes: BTreeMap<Row, Vec<PartChange>>,
    pub(super) clashes: BTreeMap<(Row, Topic), Open>,
    /// The things of each list of the joined scene, in their order.
    pub(super) lists: BTreeMap<Spot, Vec<Row>>,
}

pub(super) const fn place_of(side: Side) -> usize {
    match side {
        Side::Yours => 1,
        Side::File => 2,
    }
}

const fn other(side: Side) -> Side {
    match side {
        Side::Yours => Side::File,
        Side::File => Side::Yours,
    }
}

/// Returns the version of the scene or of the file.
pub(super) const fn version<'v, 'a>(
    versions: &'v Three<Version<'a>>,
    side: Side,
) -> &'v Version<'a> {
    let [_, yours, file] = versions;
    match side {
        Side::Yours => yours,
        Side::File => file,
    }
}

impl Plan {
    pub(super) fn new(
        versions: &Three<Version<'_>>,
        things: &BTreeMap<Row, ThingId>,
        choices: &Choices,
    ) -> Self {
        let [start, ..] = versions;
        let changes = start.rows().map(|row| (row, of_parts(versions, row)));
        let mut planner = Planner {
            versions,
            things,
            choices,
            plan: Self {
                changes: changes.filter(|(_, changes)| !changes.is_empty()).collect(),
                ..Self::default()
            },
        };
        let here = planner.find_things();
        let seats = planner.find_seats(&here);
        planner.ask_about_parts(&here);
        planner.ask_about_names(&here);
        planner.plan.lists = planner.put_in_order(&here, &seats);
        planner.plan
    }

    /// Returns the things of the joined scene, in their order.
    pub(super) fn in_order(&self, versions: &Three<Version<'_>>) -> Vec<Row> {
        let mut all = Vec::new();
        let mut waiting = vec![None];
        while let Some(owner) = waiting.pop() {
            all.extend(owner);
            let lists = self.lists_of(versions, owner).into_iter();
            let inside = lists.flat_map(|(_, rows)| rows.iter());
            let first = waiting.len();
            waiting.extend(inside.copied().map(Some));
            if let Some(inside) = waiting.get_mut(first..) {
                inside.reverse();
            }
        }
        all
    }

    /// Returns the lists of a thing, or those of the scene itself.
    /// Those that the open scene adds come last.
    pub(super) fn lists_of(
        &self,
        versions: &Three<Version<'_>>,
        owner: Option<Row>,
    ) -> Vec<(&Spot, &Vec<Row>)> {
        let [_, yours, file] = versions;
        let lists = self.lists.range((owner, String::new())..);
        let lists = lists.take_while(|((of, _), _)| *of == owner);
        let mut lists: Vec<(&Spot, &Vec<Row>)> = lists.collect();
        let place = |place: Option<usize>| place.unwrap_or(usize::MAX);
        lists.sort_by_key(|(spot, _)| (place(file.place(spot)), place(yours.place(spot))));
        lists
    }

    /// Returns what the person chose about a topic.
    pub(super) fn chosen(&self, row: Row, topic: &Topic) -> Option<Side> {
        self.clashes.get(&(row, topic.clone()))?.chosen
    }
}

struct Planner<'p, 'a> {
    versions: &'p Three<Version<'a>>,
    things: &'p BTreeMap<Row, ThingId>,
    choices: &'p Choices,
    plan: Plan,
}

impl<'a> Planner<'_, 'a> {
    const fn version(&self, side: Side) -> &Version<'a> {
        version(self.versions, side)
    }

    /// Returns the number of a thing. One that both added has that of the open scene.
    fn thing(&self, row: Row) -> Option<ThingId> {
        let known = self.things.get(&row).copied();
        known.or_else(|| self.version(Side::Yours).thing(row))
    }

    /// Notes a clash, and returns the side that counts. Without a choice it is the open scene for now. A choice only
    /// counts for the contents that the person saw.
    fn ask(&mut self, row: Row, topic: Topic, contents: impl Hash) -> Side {
        let mut seen = DefaultHasher::new();
        contents.hash(&mut seen);
        let seen = seen.finish();
        let thing = self.thing(row);
        let choice = thing.and_then(|thing| self.choices.get(&(thing, topic.clone())));
        let chosen = choice.filter(|choice| choice.seen == seen);
        let chosen = chosen.map(|choice| choice.side);
        let not_found_with = (topic == Topic::Name)
            .then(|| self.not_found_with(row))
            .flatten();
        let open = Open {
            chosen,
            seen,
            not_found_with,
        };
        let open = self.plan.clashes.entry((row, topic)).or_insert(open);
        open.chosen.unwrap_or(Side::Yours)
    }

    /// Returns the side whose name for a thing no value can find, while a new value of the other one points to it.
    fn not_found_with(&self, row: Row) -> Option<Side> {
        let mut sides = [Side::Yours, Side::File].into_iter();
        sides.find(|side| {
            let version = self.version(*side);
            let has_no_name = version.has(row) && version.short_name(row).is_none();
            has_no_name && self.pointed_anew(other(*side)).contains(&row)
        })
    }

    /// Finds the things of the joined scene.
    fn find_things(&mut self) -> BTreeSet<Row> {
        let [start, yours, file] = self.versions;
        let both = start.rows().filter(|row| yours.has(*row) && file.has(*row));
        let mut here: BTreeSet<Row> = both.collect();
        for by in [Side::File, Side::Yours] {
            let keeper = other(by);
            let touched = self.touched(keeper);
            for (outer, rows) in self.deleted(by) {
                let [was, now] =
                    [start, self.version(keeper)].map(|version| contents(version, outer));
                let has_new_comments = || {
                    let comments = |(_, beside): &(String, String)| beside.clone();
                    let [was, now] =
                        [&was, &now].map(|all| all.iter().map(comments).collect::<String>());
                    was != now
                };
                let is_touched = rows.iter().any(|row| touched.contains(row)) || has_new_comments();
                if is_touched && self.ask(outer, Topic::Exists, now) == keeper {
                    here.extend(rows);
                }
            }
        }
        for side in [Side::Yours, Side::File] {
            let version = self.version(side);
            for thing in version.tree.all_of(version.tree.top) {
                // The one around a thing comes before it.
                if let Some(row) = version.row(thing)
                    && !start.has(row)
                    && version.owner(row).is_none_or(|owner| here.contains(&owner))
                {
                    here.insert(row);
                }
            }
        }
        here
    }

    /// Returns the things that only one of the two deleted. Those inside each other are one group, by the outer one.
    fn deleted(&self, by: Side) -> BTreeMap<Row, Vec<Row>> {
        let [start, ..] = self.versions;
        let (remover, keeper) = (self.version(by), self.version(other(by)));
        let is_gone = |row: &Row| start.has(*row) && !remover.has(*row) && keeper.has(*row);
        let mut groups: BTreeMap<Row, Vec<Row>> = BTreeMap::new();
        for row in start.rows().filter(is_gone) {
            // One that the other side took out of it is a question of its own.
            let above = std::iter::successors(Some(row), |row| {
                let owner = start.owner(*row).filter(is_gone);
                owner.filter(|owner| keeper.owner(*row) == Some(*owner))
            });
            groups
                .entry(above.last().unwrap_or(row))
                .or_default()
                .push(row);
        }
        groups
    }

    /// Returns the things that one of the two changed, put something into, or points to anew.
    fn touched(&self, by: Side) -> HashSet<Row> {
        let [start, ..] = self.versions;
        let version = self.version(by);
        let mut touched = HashSet::new();
        for row in version.rows() {
            let changes = self.plan.changes.get(&row).into_iter().flatten();
            let mut changes = changes.filter(|change| change.is_by(by));
            let is_moved = version.spot(row) != start.spot(row);
            if changes.next().is_some() || is_moved {
                touched.insert(row);
            }
            if is_moved {
                touched.extend(version.owner(row));
            }
        }
        touched.extend(self.pointed_anew(by));
        for (spot, now) in &version.lists {
            let was = start.lists.get(spot).into_iter().flatten();
            let was = was.filter(|row| version.spot(**row) == Some(spot));
            let now = now.iter().filter(|row| start.spot(**row) == Some(spot));
            if !was.eq(now) {
                touched.extend(spot.0);
            }
        }
        touched
    }

    /// Returns the things to which a new value of one of the two points.
    fn pointed_anew(&self, by: Side) -> HashSet<Row> {
        let [start, ..] = self.versions;
        let version = self.version(by);
        let mut pointed = HashSet::new();
        for row in version.rows() {
            if start.has(row) {
                let changes = self.plan.changes.get(&row).into_iter().flatten();
                for change in changes.filter(|change| change.is_by(by)) {
                    let text = change.texts().into_iter().nth(place_of(by)).flatten();
                    pointed.extend(text.iter().flat_map(|text| rows_in(text)));
                }
            } else {
                let groups = version.groups(row);
                let parts = groups.values().flatten();
                pointed.extend(parts.flat_map(|part| rows_in(&part.core)));
            }
        }
        pointed
    }

    /// Notes the things that one of the two left without a name while a new value of the other one needs it.
    fn ask_about_names(&mut self, here: &BTreeSet<Row>) {
        let [start, ..] = self.versions;
        for by in [Side::Yours, Side::File] {
            let version = self.version(by);
            let is_nameless = |row: &Row| {
                let was = start.short_name(*row).filter(|_| version.has(*row));
                was.is_some() && version.short_name(*row).is_none()
            };
            let changed = self.plan.changes.keys().copied();
            let nameless: Vec<Row> = changed
                .filter(|row| here.contains(row) && is_nameless(row))
                .collect();
            if nameless.is_empty() {
                continue;
            }
            let pointed = self.pointed_anew(other(by));
            for row in nameless.into_iter().filter(|row| pointed.contains(row)) {
                self.ask(row, Topic::Name, start.short_name(row));
            }
        }
    }

    /// Finds the list in which each thing is.
    fn find_seats(&mut self, here: &BTreeSet<Row>) -> BTreeMap<Row, Spot> {
        let [start, yours, file] = self.versions;
        let mut sides: BTreeMap<Row, Side> = BTreeMap::new();
        for row in here {
            let side = match (yours.spot(*row), file.spot(*row)) {
                (Some(own), Some(other)) => {
                    let was = start.spot(*row);
                    if own == other || was == Some(own) {
                        Side::File
                    } else if was == Some(other) {
                        Side::Yours
                    } else {
                        self.ask(*row, Topic::Place, (own, other))
                    }
                }
                (Some(_), None) => Side::Yours,
                _ => Side::File,
            };
            sides.insert(*row, side);
        }
        let (mut forced, mut at_the_top) = (BTreeSet::new(), BTreeSet::<Row>::new());
        loop {
            let seats = sides.iter().map(|(row, side)| {
                let is_loose = at_the_top.contains(row);
                let seat = (!is_loose).then(|| self.seat(here, *row, *side));
                (*row, seat.unwrap_or_default())
            });
            let seats: BTreeMap<Row, Spot> = seats.collect();
            let Some(circle) = find_circle(&seats) else {
                return seats;
            };
            // Each of the two alone has no circle, so things of both are in it.
            let moved = circle.iter().copied().filter(|row| {
                sides.get(row) == Some(&Side::Yours)
                    && file.has(*row)
                    && yours.spot(*row) != file.spot(*row)
            });
            let first = moved.into_iter().find(|row| !forced.contains(row));
            let ways = circle.iter().map(|row| [yours.spot(*row), file.spot(*row)]);
            let ways: Vec<_> = ways.collect();
            let counts = first.map_or(Side::Yours, |row| self.ask(row, Topic::Place, &ways));
            if let (Side::File, Some(row)) = (counts, first) {
                sides.insert(row, Side::File);
                continue;
            }
            let mut is_new = false;
            for row in circle.iter().filter(|row| yours.has(**row)) {
                sides.insert(*row, Side::Yours);
                is_new |= forced.insert(*row);
            }
            if !is_new {
                at_the_top.extend(circle.first());
            }
        }
    }

    /// Returns where a thing is on one side. When what it was in is gone, it stays where it was, or at the top.
    fn seat(&self, here: &BTreeSet<Row>, row: Row, side: Side) -> Spot {
        let [start, ..] = self.versions;
        let places = [self.version(side), self.version(other(side)), start];
        let mut spots = places.into_iter().filter_map(|version| version.spot(row));
        let found = spots.find(|(owner, _)| owner.is_none_or(|owner| here.contains(&owner)));
        found.cloned().unwrap_or_default()
    }

    /// Notes what both changed about the parts of a thing that both have.
    fn ask_about_parts(&mut self, here: &BTreeSet<Row>) {
        let [_, yours, file] = self.versions;
        let both = |row: &Row| here.contains(row) && yours.has(*row) && file.has(*row);
        let changes = self.plan.changes.iter().filter(|(row, _)| both(row));
        let clashes = changes.flat_map(|(row, changes)| {
            let clashes = changes.iter().filter(|change| change.clashes());
            clashes.map(|change| (*row, change.topic.clone(), change.texts()))
        });
        for (row, topic, texts) in clashes.collect::<Vec<_>>() {
            self.ask(row, topic, texts);
        }
    }

    /// Puts the things of every list in order.
    fn put_in_order(
        &mut self,
        here: &BTreeSet<Row>,
        seats: &BTreeMap<Row, Spot>,
    ) -> BTreeMap<Spot, Vec<Row>> {
        let mut members: BTreeMap<&Spot, BTreeSet<Row>> = BTreeMap::new();
        for row in here {
            if let Some(spot) = seats.get(row) {
                members.entry(spot).or_default().insert(*row);
            }
        }
        let lists = members.into_iter().map(|(spot, members)| {
            let order = self.versions.each_ref().map(|version| {
                let all = version.lists.get(spot).into_iter().flatten().copied();
                all.filter(|row| members.contains(row))
                    .collect::<Vec<Row>>()
            });
            let first = self.order_that_counts(&order);
            (spot.clone(), merge(&order, first, members))
        });
        lists.collect()
    }

    /// Returns the side whose order of a list counts. When both changed it in another way, the person chooses.
    fn order_that_counts(&mut self, order: &Three<Vec<Row>>) -> Side {
        let [start, yours, file] = order;
        let in_file: HashSet<Row> = file.iter().copied().collect();
        let in_both: HashSet<Row> = yours
            .iter()
            .copied()
            .filter(|row| in_file.contains(row))
            .collect();
        let [start, yours, file] = [start, yours, file].map(|order| {
            let order = order.iter().copied().filter(|row| in_both.contains(row));
            order.collect::<Vec<Row>>()
        });
        if yours == file || start == yours {
            return Side::File;
        }
        if start == file {
            return Side::Yours;
        }
        // The question is about a thing that the scene moved.
        let places: HashMap<Row, usize> = file.iter().copied().zip(0..).collect();
        let now = yours.iter().filter_map(|row| places.get(row).copied());
        let stays = longest_rise(&now.collect::<Vec<_>>());
        let stays: HashSet<Row> = stays
            .into_iter()
            .filter_map(|at| yours.get(at).copied())
            .collect();
        let mut moved = yours.iter().filter(|row| !stays.contains(*row));
        // Where both only added the same things, any order is fine.
        let moved = moved.find(|row| self.thing(**row).is_some()).copied();
        moved.map_or(Side::File, |row| {
            self.ask(row, Topic::Order, (&yours, &file))
        })
    }
}

/// Returns the texts of a thing and of everything in it, each with the comments in and beside it.
fn contents(version: &Version<'_>, row: Row) -> Vec<(String, String)> {
    let things = version.thing(row).into_iter();
    let things = things.flat_map(|thing| version.tree.with_all_in_it(thing));
    let parts = things.filter_map(|thing| version.tree.things.get(&thing));
    let parts = parts.flat_map(|thing| &thing.parts);
    let texts = parts.map(|part| {
        let core = if part.list().is_some() {
            ""
        } else {
            part.core()
        };
        (plain(core), comments_in(part.text.as_str()))
    });
    texts.collect()
}

/// Returns things that are inside each other, when there are some.
fn find_circle(seats: &BTreeMap<Row, Spot>) -> Option<Vec<Row>> {
    let mut done: HashSet<Row> = HashSet::new();
    for row in seats.keys() {
        let mut way: Vec<Row> = Vec::new();
        let mut on_the_way: HashSet<Row> = HashSet::new();
        let mut next = Some(*row);
        while let Some(row) = next.filter(|row| !done.contains(row)) {
            if !on_the_way.insert(row) {
                let circle = way.iter().skip_while(|other| **other != row);
                let mut circle: Vec<Row> = circle.copied().collect();
                circle.sort_unstable();
                return Some(circle);
            }
            way.push(row);
            next = seats.get(&row).and_then(|(owner, _)| *owner);
        }
        done.extend(way);
    }
    None
}

/// Joins two orders of a list. What the second one has alone stays behind the thing that it stood behind.
fn merge(order: &Three<Vec<Row>>, first: Side, mut members: BTreeSet<Row>) -> Vec<Row> {
    let [_, yours, file] = order;
    let (first, second) = match first {
        Side::Yours => (yours, file),
        Side::File => (file, yours),
    };
    let mut all = first.clone();
    let mut there: HashSet<Row> = all.iter().copied().collect();
    let mut before = None;
    for row in second {
        if there.insert(*row) {
            let at = before.and_then(|before| all.iter().position(|other| *other == before));
            all.insert(at.map_or(0, |at| at.saturating_add(1)), *row);
        }
        before = Some(*row);
    }
    // Things can also come back to a list in which neither of the two has them.
    members.retain(|row| !there.contains(row));
    all.extend(members);
    all
}

impl PartChange {
    pub(super) const fn is_by(&self, side: Side) -> bool {
        match side {
            Side::Yours => self.by_yours,
            Side::File => self.by_file,
        }
    }

    /// Whether the joined scene takes this from the open scene. What the file has is there already.
    pub(super) fn is_from_yours(&self, plan: &Plan, row: Row) -> bool {
        let is_chosen = match plan.chosen(row, &self.topic) {
            Some(side) => side == Side::Yours,
            None => self.by_yours,
        };
        is_chosen && !self.is_same
    }

    /// Returns what the open scene has.
    pub(super) fn yours(&self) -> Taken<'_> {
        match &self.what {
            What::Group([_, parts, _]) => Taken::Group(parts),
            What::Value(way, [_, value, _]) => Taken::Value(way, value.as_deref()),
        }
    }
}

/// What the joined scene takes from the open one.
pub(super) enum Taken<'c> {
    /// All parts of a group.
    Group(&'c [Written]),
    /// One value, or that there is none.
    Value(&'c [crate::edit::Step], Option<&'c str>),
}
