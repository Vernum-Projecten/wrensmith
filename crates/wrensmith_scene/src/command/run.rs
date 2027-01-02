// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Carrying out an edit.

use std::collections::BTreeSet;

use super::{Edit, Holder, Place};
use crate::document::{Broken, ListId, ThingId};
use crate::edit::{EditError, FieldPath, Work};

impl Work<'_> {
    /// Carries out an edit, and returns the things that it is about.
    pub(crate) fn run(&mut self, edit: &Edit) -> Result<Vec<ThingId>, EditError> {
        match edit {
            Edit::Add { place, things } | Edit::Paste { place, things } => {
                let (list, before) = self.resolve(place, &BTreeSet::new())?;
                self.paste(list, before, things)
            }
            Edit::Remove { things } => {
                let things = self.outer(things)?;
                for thing in &things {
                    self.detach(*thing)?;
                }
                Ok(things)
            }
            Edit::Duplicate { things } => {
                let things = self.outer(things)?.into_iter();
                things.map(|thing| self.duplicate(thing)).collect()
            }
            Edit::Rename { thing, name } => {
                self.rename(*thing, name.as_deref())?;
                Ok(vec![*thing])
            }
            Edit::Move { things, place } => self.move_things(things, place),
            Edit::Gather {
                things,
                into,
                relationship,
            } => self.gather(things, into, relationship),
            Edit::SetValue {
                things,
                part,
                field,
                value,
            } => self.set_values(things, part, field, Some(value)),
            Edit::PointTo {
                things,
                part,
                field,
                to,
                is_optional,
            } => {
                let name = self.name_for_values(*to)?;
                let value = if *is_optional {
                    format!("Some(#{name})")
                } else {
                    format!("#{name}")
                };
                self.set_values(things, part, field, Some(&value))
            }
            Edit::ResetValue {
                things,
                part,
                field,
            } => self.set_values(things, part, field, None),
            Edit::ChangeList {
                things,
                part,
                field,
                change,
            } => self.each(things, |work, thing| {
                work.change_list(thing, part, field.steps(), change)
            }),
            Edit::AddPart { things, part } => {
                self.each(things, |work, thing| work.add_part(thing, part))
            }
            Edit::AddPartAround { things, part } => {
                self.each(things, |work, thing| work.add_part(thing, part))?;
                Ok(Vec::new())
            }
            Edit::RemovePart { things, part } => self.each(things, |work, thing| {
                let at = work.find_part(thing, part)?;
                work.check_part_goes(thing, at)?;
                work.remove_part(thing, at)
            }),
            Edit::ReplacePart { things, part, new } => {
                self.each(things, |work, thing| work.replace_part(thing, part, new))
            }
        }
    }

    pub(crate) fn each(
        &mut self,
        things: &[ThingId],
        edit: impl Fn(&mut Self, ThingId) -> Result<(), EditError>,
    ) -> Result<Vec<ThingId>, EditError> {
        if things.is_empty() {
            return Err(EditError::Nothing);
        }
        for thing in things {
            edit(self, *thing)?;
        }
        Ok(things.to_vec())
    }

    fn set_values(
        &mut self,
        things: &[ThingId],
        part: &str,
        field: &FieldPath,
        value: Option<&str>,
    ) -> Result<Vec<ThingId>, EditError> {
        self.each(things, |work, thing| {
            work.set_value(thing, part, field.steps(), value)
        })
    }

    /// Returns the things that are in no other one of them, in the order of the file.
    fn outer(&self, things: &[ThingId]) -> Result<Vec<ThingId>, EditError> {
        if things.is_empty() {
            return Err(EditError::Nothing);
        }
        match things.iter().find(|thing| !self.tree.is_here(**thing)) {
            Some(gone) => Err(EditError::NoThing(*gone)),
            None => Ok(self.tree.in_order(things)),
        }
    }

    fn move_things(
        &mut self,
        things: &[ThingId],
        place: &Place,
    ) -> Result<Vec<ThingId>, EditError> {
        let things = self.outer(things)?;
        let moving: BTreeSet<ThingId> = things.iter().copied().collect();
        let owner = match place {
            Place::Before(thing) | Place::After(thing) if moving.contains(thing) => {
                return Err(EditError::IntoItself);
            }
            Place::Before(thing) | Place::After(thing) => self.tree.owner(*thing),
            Place::FirstIn(holder) | Place::LastIn(holder) => match holder {
                Holder::Top => None,
                Holder::Thing { thing, .. } => Some(*thing),
            },
        };
        let mut above = std::iter::successors(owner, |owner| self.tree.owner(*owner));
        if above.any(|owner| moving.contains(&owner)) {
            return Err(EditError::IntoItself);
        }
        let (list, before) = self.resolve(place, &moving)?;
        if self.are_there(list, before, &things) {
            return Ok(things);
        }
        for thing in &things {
            let from = self.tree.indent_of(*thing);
            self.detach(*thing)?;
            let to = self.tree.indent_in(list);
            self.shift(*thing, &from, &to)?;
            self.insert(*thing, list, before)?;
        }
        Ok(things)
    }

    fn gather(
        &mut self,
        things: &[ThingId],
        into: &str,
        relationship: &str,
    ) -> Result<Vec<ThingId>, EditError> {
        let things = self.outer(things)?;
        let first = *things.first().ok_or(EditError::Nothing)?;
        let (list, before) = self.resolve(&Place::Before(first), &BTreeSet::new())?;
        let new = self.paste(list, before, into)?;
        let holder = Holder::Thing {
            thing: *new.first().ok_or(EditError::Nothing)?,
            relationship: relationship.to_owned(),
        };
        self.move_things(&things, &Place::LastIn(holder))?;
        // Undo takes the new one away, and then the step is about the others.
        Ok(new.into_iter().chain(things).collect())
    }

    /// Whether the things stand behind each other in this place already.
    fn are_there(&self, list: ListId, before: Option<ThingId>, things: &[ThingId]) -> bool {
        let end = self.tree.lists.get(&list).and_then(|list| list.last);
        let mut next = match before {
            Some(before) => self.tree.things.get(&before).and_then(|thing| thing.before),
            None => end,
        };
        things.iter().rev().all(|thing| {
            let is_next = next == Some(*thing);
            next = self.tree.things.get(thing).and_then(|thing| thing.before);
            is_next
        })
    }

    /// Finds a list, and the thing in it before which others come. Those that move do not count.
    fn resolve(
        &mut self,
        place: &Place,
        moving: &BTreeSet<ThingId>,
    ) -> Result<(ListId, Option<ThingId>), EditError> {
        let (list, mut before) = match place {
            Place::Before(thing) => {
                let list = self.thing(*thing)?.list.ok_or(Broken)?;
                (list, Some(*thing))
            }
            Place::After(thing) => {
                let found = self.thing(*thing)?;
                (found.list.ok_or(Broken)?, found.after)
            }
            Place::FirstIn(holder) => {
                let list = self.holder(holder)?;
                (list, self.tree.children(list).next())
            }
            Place::LastIn(holder) => (self.holder(holder)?, None),
        };
        while let Some(next) = before.filter(|next| moving.contains(next)) {
            before = self.thing(next)?.after;
        }
        Ok((list, before))
    }

    fn holder(&mut self, holder: &Holder) -> Result<ListId, EditError> {
        match holder {
            Holder::Top => Ok(self.tree.top),
            Holder::Thing {
                thing,
                relationship,
            } => self.list_of(*thing, relationship),
        }
    }
}
