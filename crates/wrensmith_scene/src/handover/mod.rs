// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Handing a scene on to a copy of it, which another process has.
//!
//! The copy has no list of undo and takes no commands. It only follows, with the same numbers for
//! the same things. One form serves the whole scene, a command, undo and a file that changed.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::document::{
    Broken, Change, Changes, Document, List, ListId, Part, Seen, Thing, ThingId, Touched, Tree,
};
use crate::file::kept::{KeptFrame, KeptPart, text, trivia};
use crate::history::Done;

/// About how many bytes of text one piece of a whole scene has. A single thing can be larger.
const PIECE: usize = 1 << 20;

/// What a copy of a scene needs to become the same as the scene.
///
/// ```
/// use wrensmith_scene::{Author, Command, Document, Edit, OpenScene};
///
/// let mut scene = OpenScene::from_file("#Door\n")?;
/// let mut copy = Document::copy_of(&scene.document().hand_over())?;
/// let things = scene.document().all_things();
/// let done = scene.run(&Command::new(Author::Person, vec![Edit::Duplicate { things }]))?;
/// let changes = copy.follow(&scene.document().hand_over_change(&done))?;
/// assert_eq!(changes, done.changes);
/// assert_eq!(copy.write(), scene.document().write());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Handover(Vec<u8>);

impl Handover {
    /// Takes the bytes that another process sent. A copy looks at them when it follows.
    #[must_use]
    pub const fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Returns the bytes, to send them to another process.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

#[derive(Default, Deserialize, Serialize)]
struct Content<'a> {
    top: u64,
    mark: bool,
    /// The things that come out of their place, with all in them.
    out: Vec<u64>,
    /// The things that are new or have other contents.
    #[serde(borrow)]
    things: Vec<ThingContent<'a>>,
    /// What stands at the end of lists. Those that the copy does not have are new.
    #[serde(borrow)]
    tails: Vec<(u64, std::borrow::Cow<'a, str>)>,
    /// The places of things, in the order in which they can be put there.
    places: Vec<Place>,
    /// The things that are gone.
    removed: Vec<u64>,
}

#[derive(Deserialize, Serialize)]
struct ThingContent<'a> {
    id: u64,
    #[serde(borrow)]
    frame: KeptFrame<'a>,
    #[serde(borrow)]
    parts: Vec<KeptPart<'a>>,
}

#[derive(Deserialize, Serialize)]
struct Place {
    thing: u64,
    list: u64,
    before: Option<u64>,
}

impl<'a> Content<'a> {
    fn of(tree: &'a Tree) -> Self {
        Self {
            top: tree.top.0,
            mark: tree.mark,
            ..Self::default()
        }
    }

    fn add_list(&mut self, tree: &'a Tree, id: ListId) {
        if let Some(list) = tree.lists.get(&id) {
            self.tails.push((id.0, text(&list.tail)));
        }
    }

    /// Adds what a thing has in itself, and returns about how many bytes that is.
    fn add_thing(&mut self, tree: &'a Tree, id: ThingId) -> usize {
        let Some(thing) = tree.things.get(&id) else {
            return 0;
        };
        for list in thing.parts.iter().filter_map(Part::list) {
            self.add_list(tree, list);
        }
        self.things.push(ThingContent {
            id: id.0,
            frame: KeptFrame::of(&thing.frame),
            parts: thing.parts.iter().map(KeptPart::of).collect(),
        });
        let frame = &thing.frame;
        let around = [&frame.gap, &frame.lead, &frame.rest];
        let around: usize = around.iter().map(|text| text.len()).sum();
        let parts = thing.parts.iter();
        let parts: usize = parts.map(|part| part.gap.len() + part.text.len()).sum();
        around.saturating_add(parts)
    }

    fn pack(&self) -> Handover {
        // NOTE: `rmp_serde::to_vec`; writing plain data into memory has no way to fail, and an
        // empty answer fits no copy.
        Handover(rmp_serde::to_vec(self).unwrap_or_default())
    }
}

impl Document {
    /// Returns the whole scene in pieces, for [`Document::copy_of`].
    #[must_use]
    pub fn hand_over(&self) -> Vec<Handover> {
        let tree = &self.tree;
        let mut pieces = Vec::new();
        let mut content = Content::of(tree);
        content.add_list(tree, tree.top);
        let mut bytes = 0_usize;
        for id in self.all_things() {
            bytes = bytes.saturating_add(content.add_thing(tree, id));
            if let Some(list) = tree.things.get(&id).and_then(|thing| thing.list) {
                // Each one goes behind those that are there.
                content.places.push(Place {
                    thing: id.0,
                    list: list.0,
                    before: None,
                });
            }
            if bytes >= PIECE {
                pieces.push(content.pack());
                (content, bytes) = (Content::of(tree), 0);
            }
        }
        pieces.push(content.pack());
        pieces
    }

    /// Returns what a command, undo or a file that changed made different.
    ///
    /// Call it right after that, before anything else changes the scene.
    #[must_use]
    pub fn hand_over_change(&self, done: &Done) -> Handover {
        let (
            tree,
            Touched {
                things,
                places,
                tails,
            },
        ) = (&self.tree, &done.touched);
        let added = &done.changes.added;
        let mut content = Content::of(tree);
        let is_here = |thing: &&ThingId| tree.is_here(**thing);
        let new: BTreeSet<ThingId> = added.iter().copied().collect();
        let contents: BTreeSet<ThingId> = things.union(&new).copied().collect();
        for thing in contents.iter().filter(is_here) {
            content.add_thing(tree, *thing);
        }
        for list in tails.iter().filter(|list| tree.list_is_here(**list)) {
            content.add_list(tree, *list);
        }
        let placed: Vec<ThingId> = places.union(&new).filter(is_here).copied().collect();
        content.out = placed.iter().map(|thing| thing.0).collect();
        // The one behind a thing has its place first.
        for id in tree.by_place(placed).into_iter().rev() {
            if let Some(thing) = tree.things.get(&id)
                && let Some(list) = thing.list
            {
                content.places.push(Place {
                    thing: id.0,
                    list: list.0,
                    before: thing.after.map(|after| after.0),
                });
            }
        }
        content.removed = done.changes.removed.iter().map(|thing| thing.0).collect();
        content.pack()
    }

    /// Puts a copy together from all pieces of [`Document::hand_over`].
    ///
    /// # Errors
    ///
    /// Returns an error when a piece is damaged or missing in the middle.
    pub fn copy_of(pieces: &[Handover]) -> Result<Self, Broken> {
        let mut copy = Self::read("").map_err(|_mistake| Broken)?;
        let first = pieces.first().ok_or(Broken)?;
        let top = ListId(open(first)?.top);
        copy.tree.lists = [(top, List::default())].into();
        copy.tree.top = top;
        for piece in pieces {
            copy.follow(piece)?;
        }
        Ok(copy)
    }

    /// Makes this copy the same as its scene again, and says what changed for the view of it.
    ///
    /// # Errors
    ///
    /// Returns an error when the change is not for this copy as it is. The copy is then of no use,
    /// and needs the whole scene.
    pub fn follow(&mut self, change: &Handover) -> Result<Changes, Broken> {
        let content = open(change)?;
        let tree = &mut self.tree;
        if content.top != tree.top.0 {
            return Err(Broken);
        }
        let mut seen = Seen::default();
        let removed: BTreeSet<ThingId> = content.removed.iter().copied().map(ThingId).collect();
        let is_outer = |thing: &&ThingId| {
            let owner = tree.owner(**thing);
            owner.is_none_or(|owner| !removed.contains(&owner))
        };
        let gone: Vec<ThingId> = removed.iter().filter(is_outer).copied().collect();
        for thing in content.out.iter().copied().map(ThingId).chain(gone) {
            if tree
                .things
                .get(&thing)
                .is_some_and(|thing| thing.list.is_some())
            {
                tree.apply(Change::Unlink { thing }, &mut seen)?;
            }
        }
        for (list, tail) in &content.tails {
            let (list, tail) = (ListId(*list), trivia(tail).map_err(|_damaged| Broken)?);
            tree.lists.entry(list).or_default();
            tree.apply(Change::Tail { list, tail }, &mut seen)?;
        }
        let mut lists = BTreeSet::new();
        for new in &content.things {
            let thing = ThingId(new.id);
            let old = &tree
                .things
                .entry(thing)
                .or_insert_with(Thing::default)
                .parts;
            lists.extend(old.iter().filter_map(Part::list));
            let take = old.len();
            let frame = new.frame.open().map_err(|_damaged| Broken)?;
            let put = new.parts.iter().map(KeptPart::open);
            let put = put.collect::<Result<_, _>>().map_err(|_damaged| Broken)?;
            tree.apply(Change::Frame { thing, frame }, &mut seen)?;
            let at = 0;
            let parts = Change::Parts {
                thing,
                at,
                take,
                put,
            };
            tree.apply(parts, &mut seen)?;
        }
        for place in &content.places {
            let link = Change::Link {
                thing: ThingId(place.thing),
                list: ListId(place.list),
                before: place.before.map(ThingId),
            };
            tree.apply(link, &mut seen)?;
        }
        tree.mark = content.mark;
        // Nothing brings back what is gone. When it comes again, it comes whole.
        for thing in removed {
            if tree.is_here(thing) {
                return Err(Broken);
            }
            tree.forget(thing);
        }
        let has_no_owner = |list: &ListId| {
            let list = tree.lists.get(list);
            list.is_some_and(|list| list.owner.is_none())
        };
        for list in lists.into_iter().filter(has_no_owner).collect::<Vec<_>>() {
            tree.forget_list(list);
        }
        Ok(seen.sum_up(tree).0)
    }
}

fn open(handover: &Handover) -> Result<Content<'_>, Broken> {
    rmp_serde::from_slice(&handover.0).map_err(|_damaged| Broken)
}
