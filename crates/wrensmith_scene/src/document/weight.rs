// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How much a scene holds, for the limits.

use super::tree::{ListId, Part, Thing, ThingId, Tree};
use crate::text::large;

/// The memory that a thing or a part needs beside its text.
const EACH: usize = 128;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Weight {
    pub(crate) bytes: usize,
    pub(crate) things: usize,
    /// The things and their parts together, as the reader counts them.
    pub(crate) parts: usize,
    /// How many brackets stand inside each other.
    pub(crate) depth: usize,
}

impl Weight {
    /// Counts the two together. The depth is that of the deeper one.
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.saturating_add(other.bytes),
            things: self.things.saturating_add(other.things),
            parts: self.parts.saturating_add(other.parts),
            depth: self.depth.max(other.depth),
        }
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.saturating_sub(other.bytes),
            things: self.things.saturating_sub(other.things),
            parts: self.parts.saturating_sub(other.parts),
            depth: self.depth,
        }
    }

    /// Returns about how much memory it takes.
    pub(crate) const fn memory(self) -> usize {
        self.bytes.saturating_add(self.parts.saturating_mul(EACH))
    }
}

impl Tree {
    /// Weighs a thing with everything in it.
    pub(crate) fn weigh(&self, thing: ThingId) -> Weight {
        self.weigh_all(vec![(thing, 0)])
    }

    /// Weighs a part, with the things in its list.
    pub(crate) fn weigh_part(&self, part: &Part) -> Weight {
        let own = own_weight(part);
        part.list()
            .map_or(own, |list| own.and(self.weigh_list(list, 1)))
    }

    pub(crate) fn weigh_list(&self, list: ListId, depth: usize) -> Weight {
        let tail = self.lists.get(&list).map_or(0, |list| list.tail.len());
        let things = self.children(list).map(|thing| (thing, depth)).collect();
        self.weigh_all(things).and(Weight {
            bytes: tail,
            depth,
            ..Weight::default()
        })
    }

    fn weigh_all(&self, mut waiting: Vec<(ThingId, usize)>) -> Weight {
        let mut all = Weight::default();
        while let Some((id, depth)) = waiting.pop() {
            let Some(thing) = self.things.get(&id) else {
                continue;
            };
            all = all.and(weigh_frame(thing));
            for part in &thing.parts {
                let mut own = own_weight(part);
                own.depth = own.depth.saturating_add(depth);
                if let Some(list) = part.list() {
                    let inside = depth.saturating_add(1);
                    own.depth = own.depth.max(inside);
                    own.bytes = own
                        .bytes
                        .saturating_add(self.lists.get(&list).map_or(0, |list| list.tail.len()));
                    waiting.extend(self.children(list).map(|thing| (thing, inside)));
                }
                all = all.and(own);
            }
        }
        all
    }

    /// Returns how many brackets stand around the things of a list.
    pub(crate) fn depth_of(&self, list: ListId) -> usize {
        let owner = self.lists.get(&list).and_then(|list| list.owner);
        owner.map_or(0, |owner| self.above(owner).count())
    }
}

/// Weighs a thing without its parts.
pub(super) fn weigh_frame(thing: &Thing) -> Weight {
    let frame = &thing.frame;
    let texts = [&frame.gap, &frame.lead, &frame.rest];
    let texts = texts.iter().map(|text| text.len()).sum::<usize>();
    Weight {
        bytes: texts.saturating_add(if frame.separator { 2 } else { 0 }),
        things: 1,
        parts: 1,
        depth: 0,
    }
}

/// Weighs a part without the things in its list.
pub(super) fn own_weight(part: &Part) -> Weight {
    let close = part.list().map_or(0, |_| part.last_text().len());
    Weight {
        bytes: part
            .gap
            .len()
            .saturating_add(part.text.len())
            .saturating_add(close),
        things: 0,
        parts: 1,
        depth: large(part.depth),
    }
}
