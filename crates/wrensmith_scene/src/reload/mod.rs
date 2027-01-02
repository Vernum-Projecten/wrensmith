// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Taking over a file that changed outside, so that what is the same keeps its identity.

mod matching;

use std::collections::{BTreeMap, BTreeSet};

use crate::document::{Broken, Change, Frame, Kind, List, ListId, Part, Thing, ThingId, Tree};
use crate::edit::{EditError, Work};
use matching::{Pairs, Sure};

/// Makes the scene the same as another one, and returns the things that differ.
pub(crate) fn follow(work: &mut Work<'_>, other: &Tree) -> Result<Vec<ThingId>, EditError> {
    let pairs = matching::find(work.tree, other, Sure::Roughly);
    follow_pairs(work, other, pairs)
}

/// Returns the things of the other scene that are surely in this one too, each with the one here.
pub(crate) fn same_things(tree: &Tree, other: &Tree) -> BTreeMap<ThingId, ThingId> {
    matching::find(tree, other, Sure::Certainly).things
}

/// Makes the scene the same as another one of which it is known which things are the same.
pub(crate) fn follow_known(
    work: &mut Work<'_>,
    other: &Tree,
    things: BTreeMap<ThingId, ThingId>,
) -> Result<Vec<ThingId>, EditError> {
    let pairs = Pairs::known(work.tree, other, things);
    follow_pairs(work, other, pairs)
}

fn follow_pairs(
    work: &mut Work<'_>,
    other: &Tree,
    pairs: Pairs,
) -> Result<Vec<ThingId>, EditError> {
    if work.tree.mark != other.mark {
        work.apply(Change::Mark(other.mark))?;
    }
    let mut follower = Follower::prepare(work, other, pairs);
    let all = other.all_of(other.top);
    for thing in &all {
        follower.follow_thing(*thing)?;
    }
    let lists = all.iter().filter_map(|thing| other.things.get(thing));
    let lists = lists.flat_map(|thing| thing.parts.iter().filter_map(Part::list));
    for list in std::iter::once(other.top).chain(lists) {
        follower.follow_list(list)?;
    }
    let mut touched = BTreeSet::new();
    let things = follower.touched.into_iter();
    Ok(things.filter(|thing| touched.insert(*thing)).collect())
}

struct Follower<'w, 'a, 'o> {
    work: &'w mut Work<'a>,
    other: &'o Tree,
    /// Which thing and list of ours stands for each one of the other scene.
    things: BTreeMap<ThingId, ThingId>,
    lists: BTreeMap<ListId, ListId>,
    /// Those that were not here before.
    new: BTreeSet<ThingId>,
    touched: Vec<ThingId>,
}

impl<'w, 'a, 'o> Follower<'w, 'a, 'o> {
    /// Makes an empty place for everything that is new.
    fn prepare(work: &'w mut Work<'a>, other: &'o Tree, pairs: Pairs) -> Self {
        let Pairs {
            mut things,
            mut lists,
            ..
        } = pairs;
        lists.insert(other.top, work.tree.top);
        let mut new = BTreeSet::new();
        for id in other.all_of(other.top) {
            things.entry(id).or_insert_with(|| {
                let made = work.tree.new_thing(Frame::default(), Vec::new());
                new.insert(made);
                made
            });
            let parts = other.things.get(&id).map_or(&[][..], |thing| &thing.parts);
            for list in parts.iter().filter_map(Part::list) {
                lists.entry(list).or_insert_with(|| {
                    let made = ListId(work.tree.new_number());
                    work.tree.lists.insert(made, List::default());
                    made
                });
            }
        }
        Self {
            work,
            other,
            things,
            lists,
            new,
            touched: Vec::new(),
        }
    }

    /// Gives a thing the parts and the space of the other one.
    fn follow_thing(&mut self, id: ThingId) -> Result<(), EditError> {
        let other = self.other.things.get(&id).ok_or(Broken)?;
        let id = *self.things.get(&id).ok_or(Broken)?;
        let ours = self.work.tree.things.get(&id).ok_or(Broken)?;
        let mut parts = Vec::with_capacity(other.parts.len());
        for part in &other.parts {
            let mut part = part.clone();
            if let Kind::List(listed) = &mut part.kind {
                listed.list = *self.lists.get(&listed.list).ok_or(Broken)?;
            }
            parts.push(part);
        }
        let is_same = |(ours, other): &(&Part, &Part)| ours == other;
        let start = ours.parts.iter().zip(&parts).take_while(is_same).count();
        let (old, rest) = (ours.parts.get(start..), parts.get(start..));
        let (old, rest) = (old.unwrap_or_default(), rest.unwrap_or_default());
        let end = old.iter().rev().zip(rest.iter().rev());
        let end = end.take_while(is_same).count();
        let take = old.len().saturating_sub(end);
        let put = rest.get(..rest.len().saturating_sub(end));
        // The pieces must not keep the whole new file in memory.
        let put: Vec<Part> = put
            .unwrap_or_default()
            .iter()
            .map(Part::on_its_own)
            .collect();
        let frame_differs = ours.frame != other.frame;
        if take > 0 || !put.is_empty() {
            self.touched.push(id);
            self.change(
                id,
                Change::Parts {
                    thing: id,
                    at: start,
                    take,
                    put,
                },
            )?;
        }
        if frame_differs {
            let frame = Frame {
                gap: other.frame.gap.on_its_own(),
                lead: other.frame.lead.on_its_own(),
                rest: other.frame.rest.on_its_own(),
                separator: other.frame.separator,
            };
            self.change(id, Change::Frame { thing: id, frame })?;
        }
        Ok(())
    }

    /// Changes a thing. Undo needs no way back for one that did not exist before.
    fn change(&mut self, id: ThingId, change: Change) -> Result<(), EditError> {
        if self.new.contains(&id) {
            self.work.change_new(change)
        } else {
            self.work.apply(change)
        }
    }

    /// Gives a list the things of the other one, in their order.
    fn follow_list(&mut self, id: ListId) -> Result<(), EditError> {
        let ours = *self.lists.get(&id).ok_or(Broken)?;
        let wanted: Vec<ThingId> = self
            .other
            .children(id)
            .filter_map(|thing| self.things.get(&thing).copied())
            .collect();
        let places: BTreeMap<ThingId, usize> = wanted
            .iter()
            .enumerate()
            .map(|(place, thing)| (*thing, place))
            .collect();
        let there: Vec<ThingId> = self.work.tree.children(ours).collect();
        let known: Vec<(ThingId, usize)> = there
            .iter()
            .filter_map(|thing| Some((*thing, *places.get(thing)?)))
            .collect();
        let numbers: Vec<usize> = known.iter().map(|(_, place)| *place).collect();
        let stays: BTreeSet<ThingId> = longest_rise(&numbers)
            .into_iter()
            .filter_map(|at| known.get(at).map(|(thing, _)| *thing))
            .collect();
        for thing in there {
            if !stays.contains(&thing) {
                self.touched.push(thing);
                self.work.apply(Change::Unlink { thing })?;
            }
        }
        let mut before = None;
        for thing in wanted.into_iter().rev() {
            if !stays.contains(&thing) {
                self.touched.push(thing);
                let found = self.work.tree.things.get(&thing);
                if found.is_some_and(|thing: &Thing| thing.list.is_some()) {
                    self.work.apply(Change::Unlink { thing })?;
                }
                self.work.apply(Change::Link {
                    thing,
                    list: ours,
                    before,
                })?;
            }
            before = Some(thing);
        }
        let tail = &self.other.lists.get(&id).ok_or(Broken)?.tail;
        if self.work.tree.lists.get(&ours).ok_or(Broken)?.tail != *tail {
            let tail = tail.on_its_own();
            self.work.apply(Change::Tail { list: ours, tail })?;
        }
        Ok(())
    }
}

/// Finds the most places that already stand in the right order, so that few things move.
pub(crate) fn longest_rise(numbers: &[usize]) -> Vec<usize> {
    // For each length, where the rise of that length with the lowest end stops.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(numbers.len());
    for (at, number) in numbers.iter().enumerate() {
        let length = ends.partition_point(|end| numbers.get(*end) < Some(number));
        before.push(
            length
                .checked_sub(1)
                .and_then(|last| ends.get(last).copied()),
        );
        match ends.get_mut(length) {
            Some(end) => *end = at,
            None => ends.push(at),
        }
    }
    let mut rise = Vec::with_capacity(ends.len());
    let mut next = ends.last().copied();
    while let Some(at) = next {
        rise.push(at);
        next = before.get(at).copied().flatten();
    }
    rise.reverse();
    rise
}

#[cfg(test)]
mod tests {
    use super::longest_rise;

    #[test]
    fn the_longest_rise_is_found() {
        assert_eq!(longest_rise(&[]), [0_usize; 0]);
        assert_eq!(longest_rise(&[1, 2, 3, 0]), [0, 1, 2]);
        assert_eq!(longest_rise(&[3, 0, 1, 2]), [1, 2, 3]);
        assert_eq!(longest_rise(&[2, 1, 0]).len(), 1);
    }
}
