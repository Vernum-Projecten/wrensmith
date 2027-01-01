// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The five ways in which a scene can change. Each one gives back its opposite.
//!
//! Undo applies the opposites in the reverse order. They hold whole pieces of text, so the bytes
//! come back exactly.

use std::collections::{BTreeMap, BTreeSet};

use super::tree::{Frame, List, ListId, Part, ThingId, Tree};
use super::weight::{Weight, own_weight, weigh_frame};
use crate::text::Text;

/// One change of the tree.
#[derive(Debug)]
pub(crate) enum Change {
    /// Other space and comments around a thing.
    Frame { thing: ThingId, frame: Frame },
    /// Other space and comments at the end of a list.
    Tail { list: ListId, tail: Text },
    /// Other parts in the place of some parts of a thing.
    Parts {
        thing: ThingId,
        at: usize,
        take: usize,
        put: Vec<Part>,
    },
    /// Takes a thing out of its list, with everything in it.
    Unlink { thing: ThingId },
    /// Puts a thing that is in no list before another one, or at the end.
    Link {
        thing: ThingId,
        list: ListId,
        before: Option<ThingId>,
    },
    /// Writes the mark at the start of the file, or leaves it out.
    Mark(bool),
}

/// The list of undo does not fit the scene. That is a mistake in Wrensmith.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the steps of undo do not fit this scene")]
pub struct Broken;

/// What changed in a scene, so that the view of it can follow without reading it again.
///
/// Take the new state from the document. When you follow it, make the added things first, then move
/// the moved ones, then look at the parts, and remove things last.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Changes {
    /// Every new thing, also those inside another new one. A thing comes after the one it is in.
    pub added: Vec<ThingId>,
    /// The things that have another place, among others or in another thing. What is in them came
    /// along, and is not named.
    pub moved: Vec<ThingId>,
    /// The parts that differ, for the things that were there before and still are.
    pub parts: Vec<PartsChanged>,
    /// Every thing that is gone, also those that were inside another one.
    pub removed: Vec<ThingId>,
}

/// The parts of a thing that differ.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PartsChanged {
    /// The thing.
    pub thing: ThingId,
    /// The keys of the parts, such as `village::House`, `@village::House` or `#` for its name. A
    /// part that is gone or new has its key here too.
    pub keys: Vec<String>,
}

impl Changes {
    /// Whether nothing changed but space and comments.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.moved.is_empty()
            && self.parts.is_empty()
            && self.removed.is_empty()
    }
}

/// Watches changes go by, to tell afterwards what they did together.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    /// The things that were in the scene and were taken out of it at some moment.
    was_here: BTreeSet<ThingId>,
    /// Those that were taken out themselves, and not with the thing around them.
    unlinked: BTreeSet<ThingId>,
    /// The things that came and were not in the scene before.
    new: BTreeSet<ThingId>,
    linked: Vec<ThingId>,
    parts: BTreeMap<ThingId, BTreeSet<String>>,
    touched: Touched,
}

/// The pieces of a scene that are not what they were, for a copy of it. Some can be gone by now.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Touched {
    /// The things whose own texts were set.
    pub(crate) things: BTreeSet<ThingId>,
    /// The things that were put somewhere or taken away.
    pub(crate) places: BTreeSet<ThingId>,
    /// The lists that end in another way.
    pub(crate) tails: BTreeSet<ListId>,
}

impl Seen {
    fn leaves(&mut self, tree: &Tree, thing: ThingId) {
        let all = tree.with_all_in_it(thing).into_iter();
        self.was_here
            .extend(all.filter(|thing| !self.new.contains(thing)));
    }

    fn comes(&mut self, tree: &Tree, thing: ThingId) {
        let all = tree.with_all_in_it(thing).into_iter();
        self.new
            .extend(all.filter(|thing| !self.was_here.contains(thing)));
        self.linked.push(thing);
    }

    /// Notes the keys whose parts are not the same on both sides, or not in the same order.
    fn parts(&mut self, thing: ThingId, old: &[Part], new: &[Part]) {
        let by_key = |parts: &[Part]| {
            let mut keys: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for part in parts.iter().filter(|part| part.list().is_none()) {
                let same = keys.entry(part.key()).or_default();
                same.push(part.core().to_owned());
            }
            keys
        };
        let (old, new) = (by_key(old), by_key(new));
        let differs = |key: &&String| old.get(*key) != new.get(*key);
        let keys: Vec<String> = old
            .keys()
            .chain(new.keys())
            .filter(differs)
            .cloned()
            .collect();
        if !keys.is_empty() {
            self.parts.entry(thing).or_default().extend(keys);
        }
    }

    fn touch(&mut self, change: &Change) {
        match change {
            Change::Frame { thing, .. } | Change::Parts { thing, .. } => {
                self.touched.things.insert(*thing);
            }
            Change::Link { thing, .. } | Change::Unlink { thing } => {
                self.touched.places.insert(*thing);
            }
            Change::Tail { list, .. } => {
                self.touched.tails.insert(*list);
            }
            Change::Mark(_) => {}
        }
    }

    /// Says what all changes did together, for a view and for a copy.
    pub(crate) fn sum_up(self, tree: &Tree) -> (Changes, Touched) {
        let is_here = |thing: &ThingId| tree.is_here(*thing);
        let linked = self.linked.iter().filter(|thing| is_here(thing));
        let (mut known, mut added) = (BTreeSet::new(), Vec::new());
        for thing in linked.flat_map(|thing| tree.with_all_in_it(*thing)) {
            if self.new.contains(&thing) && known.insert(thing) {
                added.push(thing);
            }
        }
        let was_here = &self.was_here;
        let moved = self.unlinked.iter().copied();
        let removed = was_here.iter().copied();
        let parts = self.parts.into_iter();
        let changes = Changes {
            moved: moved
                .filter(|thing| was_here.contains(thing) && is_here(thing))
                .collect(),
            parts: parts
                .filter(|(thing, _)| !known.contains(thing) && is_here(thing))
                .map(|(thing, keys)| PartsChanged {
                    thing,
                    keys: keys.into_iter().collect(),
                })
                .collect(),
            removed: removed.filter(|thing| !is_here(thing)).collect(),
            added,
        };
        (changes, self.touched)
    }
}

impl Tree {
    /// Makes a change, and returns the one that takes it back.
    pub(crate) fn apply(&mut self, change: Change, seen: &mut Seen) -> Result<Change, Broken> {
        seen.touch(&change);
        self.names_go(&change);
        let back = self.make(change, seen)?;
        self.names_come(&back);
        Ok(back)
    }

    fn make(&mut self, change: Change, seen: &mut Seen) -> Result<Change, Broken> {
        match change {
            Change::Frame { thing, frame } => self.set_frame(thing, frame),
            Change::Tail { list, tail } => {
                let is_here = self.list_is_here(list);
                let found = self.lists.get_mut(&list).ok_or(Broken)?;
                let tail = std::mem::replace(&mut found.tail, tail);
                if is_here {
                    let bytes = self.weight.bytes.saturating_add(found.tail.len());
                    self.weight.bytes = bytes.saturating_sub(tail.len());
                }
                Ok(Change::Tail { list, tail })
            }
            Change::Parts {
                thing,
                at,
                take,
                put,
            } => self.splice(thing, at, take, put, seen),
            Change::Unlink { thing } => {
                if self.is_here(thing) {
                    seen.leaves(self, thing);
                    seen.unlinked.insert(thing);
                    self.weight = self.weight.without(self.weigh(thing));
                } else if seen.was_here.contains(&thing) {
                    // The thing around it left before.
                    seen.unlinked.insert(thing);
                }
                self.unlink(thing)
            }
            Change::Link {
                thing,
                list,
                before,
            } => {
                self.link(thing, list, before)?;
                if self.is_here(thing) {
                    self.weight = self.weight.and(self.weigh(thing));
                    seen.comes(self, thing);
                }
                Ok(Change::Unlink { thing })
            }
            Change::Mark(mark) => Ok(Change::Mark(std::mem::replace(&mut self.mark, mark))),
        }
    }

    pub(crate) fn list_is_here(&self, list: ListId) -> bool {
        let owner = self.lists.get(&list).and_then(|list| list.owner);
        list == self.top || owner.is_some_and(|owner| self.is_here(owner))
    }

    fn set_frame(&mut self, id: ThingId, frame: Frame) -> Result<Change, Broken> {
        let is_here = self.is_here(id);
        let thing = self.things.get_mut(&id).ok_or(Broken)?;
        let before = weigh_frame(thing);
        let old = std::mem::replace(&mut thing.frame, frame);
        if is_here {
            self.weight = self.weight.without(before).and(weigh_frame(thing));
        }
        Ok(Change::Frame {
            thing: id,
            frame: old,
        })
    }

    fn splice(
        &mut self,
        id: ThingId,
        at: usize,
        take: usize,
        put: Vec<Part>,
        seen: &mut Seen,
    ) -> Result<Change, Broken> {
        let is_here = self.is_here(id);
        let until = at.checked_add(take).ok_or(Broken)?;
        let old = &self.things.get(&id).ok_or(Broken)?.parts;
        let old = old.get(at..until).ok_or(Broken)?;
        let lists =
            |parts: &[Part]| -> BTreeSet<ListId> { parts.iter().filter_map(Part::list).collect() };
        let (gone, come) = (lists(old), lists(&put));
        // A list has one owner, and stands once in it.
        let come_count = put.iter().filter(|part| part.list().is_some()).count();
        let is_free = |list: &ListId| {
            gone.contains(list)
                || *list != self.top
                    && self
                        .lists
                        .get(list)
                        .is_some_and(|list| list.owner.is_none())
        };
        // A thing cannot be inside itself.
        let is_outside = !self.above(id).any(|list| come.contains(&list));
        if come_count != come.len() || !come.iter().all(is_free) || !is_outside {
            return Err(Broken);
        }
        let leaving: Vec<ThingId> = gone
            .difference(&come)
            .flat_map(|list| self.children(*list))
            .collect();
        // One that left can come back in the same step.
        if is_here || seen.was_here.contains(&id) {
            seen.parts(id, old, &put);
        }
        if is_here {
            for thing in &leaving {
                seen.leaves(self, *thing);
            }
            let weigh = |weight, part: &Part| self.weight_change(weight, part, &gone, &come);
            let old = old.iter().fold(Weight::default(), weigh);
            let new = put.iter().fold(Weight::default(), weigh);
            self.weight = self.weight.without(old).and(new);
        }
        for list in &gone {
            self.lists.get_mut(list).ok_or(Broken)?.owner = None;
        }
        for list in &come {
            self.lists.get_mut(list).ok_or(Broken)?.owner = Some(id);
        }
        let length = put.len();
        let thing = self.things.get_mut(&id).ok_or(Broken)?;
        let old = thing.parts.splice(at..until, put).collect();
        if is_here {
            for list in come.difference(&gone) {
                for thing in self.children(*list) {
                    seen.comes(self, thing);
                }
            }
        }
        Ok(Change::Parts {
            thing: id,
            at,
            take: length,
            put: old,
        })
    }

    /// Adds the weight of a part. A list that stays needs no look at what is in it.
    fn weight_change(
        &self,
        weight: Weight,
        part: &Part,
        gone: &BTreeSet<ListId>,
        come: &BTreeSet<ListId>,
    ) -> Weight {
        let stays = part
            .list()
            .is_some_and(|list| gone.contains(&list) && come.contains(&list));
        weight.and(if stays {
            own_weight(part)
        } else {
            self.weigh_part(part)
        })
    }

    fn unlink(&mut self, id: ThingId) -> Result<Change, Broken> {
        let thing = self.things.get_mut(&id).ok_or(Broken)?;
        let list = thing.list.take().ok_or(Broken)?;
        let (before, after) = (thing.before.take(), thing.after.take());
        self.join(list, before, after)?;
        Ok(Change::Link {
            thing: id,
            list,
            before: after,
        })
    }

    fn link(&mut self, id: ThingId, list: ListId, after: Option<ThingId>) -> Result<(), Broken> {
        let found = self.lists.get(&list).ok_or(Broken)?;
        if self.things.get(&id).ok_or(Broken)?.list.is_some() || self.is_in(list, id) {
            return Err(Broken);
        }
        let before = match after {
            Some(after) => {
                let after = self.things.get(&after).ok_or(Broken)?;
                if after.list != Some(list) {
                    return Err(Broken);
                }
                after.before
            }
            None => found.last,
        };
        self.join(list, before, Some(id))?;
        self.join(list, Some(id), after)?;
        let thing = self.things.get_mut(&id).ok_or(Broken)?;
        (thing.list, thing.before, thing.after) = (Some(list), before, after);
        Ok(())
    }

    /// Whether a list belongs to a thing, or to something in it.
    pub(crate) fn is_in(&self, list: ListId, thing: ThingId) -> bool {
        let mut owner = self.lists.get(&list).and_then(|list| list.owner);
        while let Some(found) = owner {
            if found == thing {
                return true;
            }
            owner = self.owner(found);
        }
        false
    }

    /// Makes two things of a list neighbours. Nothing on a side is the end of the list.
    fn join(
        &mut self,
        list: ListId,
        before: Option<ThingId>,
        after: Option<ThingId>,
    ) -> Result<(), Broken> {
        let list: &mut List = self.lists.get_mut(&list).ok_or(Broken)?;
        match before {
            Some(before) => self.things.get_mut(&before).ok_or(Broken)?.after = after,
            None => list.first = after,
        }
        match after {
            Some(after) => self.things.get_mut(&after).ok_or(Broken)?.before = before,
            None => list.last = before,
        }
        Ok(())
    }

    /// Finds what only this change can bring back, right after its opposite was made.
    pub(crate) fn held_by(&self, change: &Change) -> Vec<Held> {
        let is_loose = |thing: &ThingId| {
            let thing = self.things.get(thing);
            thing.is_some_and(|thing| thing.list.is_none())
        };
        let has_no_owner = |list: &ListId| {
            let list = self.lists.get(list);
            list.is_some_and(|list| list.owner.is_none())
        };
        match change {
            Change::Link { thing, .. } if is_loose(thing) => vec![Held::Thing(*thing)],
            Change::Parts { put, .. } => {
                let lists = put.iter().filter_map(Part::list).filter(has_no_owner);
                lists.map(Held::List).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Weighs what is held.
    pub(crate) fn weigh_held(&self, held: Held) -> usize {
        match held {
            Held::Thing(thing) => self.weigh(thing).memory(),
            Held::List(list) => self.weigh_list(list, 0).memory(),
        }
    }

    /// Forgets what was held, when nothing can bring it back any more.
    pub(crate) fn forget_held(&mut self, held: Held) {
        match held {
            Held::Thing(thing) => self.forget(thing),
            Held::List(list) => self.forget_list(list),
        }
    }
}

/// Something that is not in the scene and that a step of undo can bring back.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Held {
    Thing(ThingId),
    List(ListId),
}

impl Change {
    /// Weighs the change itself, without the things that it can bring back.
    pub(crate) fn memory(&self) -> usize {
        let texts = match self {
            Self::Frame { frame, .. } => {
                let texts = [&frame.gap, &frame.lead, &frame.rest];
                texts.iter().map(|text| text.len()).sum()
            }
            Self::Tail { tail, .. } => tail.len(),
            Self::Parts { put, .. } => put
                .iter()
                .map(|part| own_weight(part).memory())
                .sum::<usize>(),
            Self::Link { .. } | Self::Unlink { .. } | Self::Mark(_) => 0,
        };
        texts.saturating_add(size_of::<Self>())
    }
}
