// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a command does to the tree, step by step, so that a failure can take it back.

mod error;
pub(crate) mod fields;
mod names;
mod parts;
mod paste;
mod place;
mod rows;

use std::collections::BTreeSet;

use wrensmith_bsn::Limits;

pub(crate) use names::replace_all;
pub(crate) use paste::is_same_list;

use crate::document::{Broken, Change, Changes, ListId, Part, Seen, ThingId, Touched, Tree};
pub use error::{EditError, FieldPath, FieldPathError, Step};

/// What somebody knows about the types of a game. This crate knows none.
pub trait Types {
    /// Returns the value that a scene file needs so that one value inside it is set.
    ///
    /// A scene only has the values that differ. When a command sets `translation.x` and the file has
    /// no `translation`, its type and what has to stand beside `x` come from here.
    ///
    /// Nothing means that the type is not known, or that the value does not fit.
    fn whole_value(&self, missing: &MissingValue) -> Option<String>;
}

/// A value inside one that the file leaves out. Only somebody who knows the type can write the outer one.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MissingValue {
    /// The thing, when its file does not say all about the part, because another scene or another part can bring
    /// it along.
    pub thing: Option<ThingId>,
    /// The type of the part.
    pub part: String,
    /// The parts of the thing with this type, as they are written. Without one, the answer is a new part.
    pub parts: Vec<String>,
    /// The way to the value.
    pub field: FieldPath,
    /// How many steps of that way lead to the value that is asked for. It is the part itself after none.
    pub outer: usize,
    /// The value at the end of the way. Nothing asks for the one that is there now.
    pub value: Option<String>,
}

/// The answer of an edit, the way back, and what is different now for a view and for a copy.
type Finished<T> = (T, Vec<Change>, (Changes, Touched));

/// An edit that is going on. Every change goes through [`Work::apply`], which keeps the way back.
pub(crate) struct Work<'a> {
    pub(crate) tree: &'a mut Tree,
    /// The opposites of what was done, in the order in which it was done.
    back: Vec<Change>,
    seen: Seen,
    types: Option<&'a dyn Types>,
    /// The next free number before the edit. A replay has to give the same numbers.
    number: u64,
}

impl<'a> Work<'a> {
    pub(crate) fn start(tree: &'a mut Tree) -> Self {
        Self {
            number: tree.next,
            tree,
            back: Vec::new(),
            seen: Seen::default(),
            types: None,
        }
    }

    /// Lets the edit ask about types.
    pub(crate) const fn knowing(mut self, types: &'a dyn Types) -> Self {
        self.types = Some(types);
        self
    }

    pub(crate) fn apply(&mut self, change: Change) -> Result<(), EditError> {
        let back = self.tree.apply(change, &mut self.seen)?;
        self.back.push(back);
        Ok(())
    }

    /// Changes something that this edit made and that is not in the scene yet.
    pub(crate) fn change_new(&mut self, change: Change) -> Result<(), EditError> {
        self.tree.apply(change, &mut self.seen)?;
        Ok(())
    }

    /// Ends the edit. Returns its answer, the way back and what is different now.
    ///
    /// When it failed, or made the scene too large, everything is taken back.
    pub(crate) fn finish<T>(self, outcome: Result<T, EditError>) -> Result<Finished<T>, EditError> {
        let limits = Limits::default();
        let weight = self.tree.weight;
        let is_too_large = self.tree.length() > limits.bytes || weight.parts > limits.parts;
        let reason = match outcome {
            Ok(answer) if !is_too_large => {
                let changes = self.seen.sum_up(self.tree);
                return Ok((answer, self.back, changes));
            }
            Ok(_) => EditError::SceneTooLarge,
            Err(reason) => reason,
        };
        self.give_up()?;
        Err(reason)
    }

    /// Takes everything back, so that the scene is as it was.
    fn give_up(self) -> Result<(), Broken> {
        let mut nobody = Seen::default();
        let mut dropped = Vec::new();
        for change in self.back.into_iter().rev() {
            dropped.push(self.tree.apply(change, &mut nobody)?);
        }
        // What the edit made is in no list now, and nothing can bring it back.
        for change in &dropped {
            for held in self.tree.held_by(change) {
                self.tree.forget_held(held);
            }
        }
        let new: BTreeSet<ThingId> = self
            .tree
            .things
            .range(ThingId(self.number)..)
            .map(|(id, _)| *id)
            .collect();
        for thing in new {
            self.tree.forget(thing);
        }
        drop(self.tree.lists.split_off(&ListId(self.number)));
        self.tree.next = self.number;
        Ok(())
    }

    /// Finds a thing that is in the scene now.
    pub(crate) fn thing(&self, id: ThingId) -> Result<&crate::document::Thing, EditError> {
        let thing = self.tree.things.get(&id);
        let thing = thing.filter(|_| self.tree.is_here(id));
        thing.ok_or(EditError::NoThing(id))
    }

    /// Refuses what would nest too many brackets for the reader.
    fn check_depth(&self, list: ListId, depth: usize) -> Result<(), EditError> {
        let depth = self.tree.depth_of(list).saturating_add(depth);
        if depth > Limits::default().depth {
            Err(EditError::TooDeep)
        } else {
            Ok(())
        }
    }

    /// Puts other parts in the place of some, when they differ.
    fn put_parts(
        &mut self,
        thing: ThingId,
        at: usize,
        mut take: usize,
        mut put: Vec<Part>,
    ) -> Result<(), EditError> {
        let found = self.tree.things.get(&thing).ok_or(Broken)?;
        let mut before = at
            .checked_sub(1)
            .and_then(|at| found.parts.get(at))
            .cloned();
        for part in &mut put {
            if let Some(before) = &before {
                part.keep_apart_from(before)?;
            }
            before = Some(part.clone());
        }
        if let Some(before) = before
            && let Some(next) = found.parts.get(at.saturating_add(take))
        {
            let mut apart = next.clone();
            apart.keep_apart_from(&before)?;
            if apart != *next {
                put.push(apart);
                take = take.saturating_add(1);
            }
        }
        let old = found.parts.get(at..at.saturating_add(take));
        if old == Some(put.as_slice()) {
            return Ok(());
        }
        if let Some(list) = found.list {
            let deepest = put.iter().map(|part| self.tree.weigh_part(part).depth);
            self.check_depth(list, deepest.max().unwrap_or_default())?;
        }
        self.apply(Change::Parts {
            thing,
            at,
            take,
            put,
        })
    }
}
