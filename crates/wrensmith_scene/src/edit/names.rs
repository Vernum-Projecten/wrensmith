// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Names, and the values that point to them.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use wrensmith_bsn::{Limits, Mistake, PartKind, Related, Sink, is_name, quote, read_into};

use super::{EditError, Work};
use crate::document::{
    Kind, Numbers, Part, ThingId, is_name_part, name_in, pointers, pointers_in, says_what_it_is,
};

/// The type for names, as Bevy registers it.
const NAME: &str = "bevy_ecs::name::Name";

/// Puts other names at some places of a text.
pub(crate) fn replace_all(text: &str, mut places: Vec<(Range<usize>, String)>) -> String {
    places.sort_by_key(|(place, _)| place.start);
    let mut new = String::with_capacity(text.len());
    let mut done = 0;
    for (place, name) in places {
        new.push_str(text.get(done..place.start).unwrap_or_default());
        new.push_str(&name);
        done = place.end;
    }
    new.push_str(text.get(done..).unwrap_or_default());
    new
}

/// Joins the words of a name, such as `Kestrel41` for `Kestrel 41`.
fn one_word(name: &str) -> String {
    name.chars()
        .filter(|letter| letter.is_alphanumeric() || *letter == '_')
        .collect()
}

/// Collects the names in a text, and what points to them.
#[derive(Default)]
struct Names {
    depth: usize,
    /// The names of the things. The outer ones are marked.
    things: Vec<(String, Range<usize>, bool)>,
    references: Vec<(String, Range<usize>)>,
}

impl<'t> Sink<'t> for Names {
    fn part(&mut self, part: wrensmith_bsn::Part<'t>) {
        if let PartKind::Name(name) = part.kind {
            let end = part.start.saturating_add(part.text.len());
            let start = end.saturating_sub(name.len());
            self.things
                .push((name.to_owned(), start..end, self.depth == 0));
        } else if part.text.contains('#') {
            self.references.extend(pointers(&part));
        }
    }

    fn list_starts(&mut self, _: Related<'t>) {
        self.depth = self.depth.saturating_add(1);
    }

    fn list_ends(&mut self, _: usize) {
        self.depth = self.depth.saturating_sub(1);
    }
}

impl Work<'_> {
    /// Gives the things in a text names that are free, before they come into this scene.
    ///
    /// The values that point to them follow. A name inside a thing only changes when something
    /// points to it, because then it has to be the only one. A value that points to nothing in the
    /// text points to the scene, and stays.
    pub(super) fn with_free_names(&mut self, text: &str) -> Result<String, Mistake> {
        let mut found = Names::default();
        read_into(text, Limits::default(), &mut found)?;
        if found.things.is_empty() {
            return Ok(text.to_owned());
        }
        let known = self.tree.names();
        let pointed: HashSet<&str> = found.references.iter().map(|(name, _)| &**name).collect();
        // A new name must mean nothing yet, also not to the text and to a value without its thing.
        let mut others = Numbers::default();
        for name in found
            .things
            .iter()
            .map(|(name, ..)| &**name)
            .chain(pointed.iter().copied())
        {
            others.add(name);
        }
        let mut new_ones: HashSet<String> = HashSet::new();
        let mut outer: HashSet<&str> = HashSet::new();
        let (mut places, mut renamed) = (Vec::new(), HashMap::new());
        for (name, place, is_outer) in &found.things {
            let is_there = known.has(name) || outer.contains(&**name) || new_ones.contains(name);
            let is_pointed_to = || known.is_pointed_to(name) || pointed.contains(&**name);
            let new = if is_there && (*is_outer || is_pointed_to()) {
                let free = known.free_name(name, &others);
                others.add(&free);
                new_ones.insert(free.clone());
                places.push((place.clone(), free.clone()));
                free
            } else {
                if *is_outer {
                    outer.insert(name);
                }
                name.clone()
            };
            // When the text has a name twice, the first one is meant.
            renamed.entry(name.clone()).or_insert(new);
        }
        for (name, place) in &found.references {
            if let Some(new) = renamed.get(name).filter(|new| *new != name) {
                places.push((place.clone(), new.clone()));
            }
        }
        Ok(replace_all(text, places))
    }

    /// Gives a thing another name, or none.
    ///
    /// A name that is one word stands behind `#`, and the values that point to the thing follow it.
    /// Any other text stands in the component `Name` behind it, as Bevy writes it. So does a word that
    /// would make a value point to another thing. A person always gets the name that was asked for.
    pub(crate) fn rename(&mut self, thing: ThingId, name: Option<&str>) -> Result<(), EditError> {
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            for name in self.short_names(thing)? {
                self.check_goes(thing, &name)?;
            }
            let is_any = |part: &Part| matches!(part.kind, Kind::Name) || is_name_part(part);
            return self.remove_names(thing, is_any);
        };
        let old = self.short_names(thing)?.pop();
        if is_name(name) && self.is_free(thing, name, old.as_deref())? {
            self.set_short_name(thing, name, old)
        } else {
            self.set_long_name(thing, name)
        }
    }

    /// Returns a name behind `#` that only this thing has, so that a value can point to it. A thing without one gets
    /// it, and people still see the name that they know.
    pub(crate) fn name_for_values(&mut self, thing: ThingId) -> Result<String, EditError> {
        let short = self.short_names(thing)?.pop();
        if let Some(name) = &short
            && self.tree.names().other_with(thing, name).is_none()
        {
            return Ok(name.clone());
        }
        let parts = &self.thing(thing)?.parts;
        let seen = parts.iter().rev().find_map(name_in);
        // The tree shows the same for a thing without a name.
        let keys = parts.iter().filter(|part| part.list().is_none());
        let keys: Vec<_> = keys.map(Part::key).collect();
        let of_part = says_what_it_is(keys.iter().map(String::as_str));
        let known = seen.as_deref().or(of_part).map(one_word);
        let word = known.filter(|word| is_name(word));
        let word = word.unwrap_or_else(|| "Thing".to_owned());
        let known = self.tree.names();
        let name = if known.has(&word) || known.is_pointed_to(&word) {
            known.free_name(&word, &Numbers::default())
        } else {
            word
        };
        self.set_short_name(thing, &name, short)?;
        if let Some(seen) = seen.filter(|seen| *seen != name) {
            self.set_long_name(thing, &seen)?;
        }
        Ok(name)
    }

    /// Returns the names of a thing behind `#`. The last one counts.
    fn short_names(&self, thing: ThingId) -> Result<Vec<String>, EditError> {
        let parts = self.thing(thing)?.parts.iter();
        let names = parts.filter(|part| matches!(part.kind, Kind::Name));
        Ok(names.filter_map(name_in).collect())
    }

    fn place_of(
        &self,
        thing: ThingId,
        is_wanted: impl Fn(&Part) -> bool,
    ) -> Result<Option<usize>, EditError> {
        Ok(self.thing(thing)?.parts.iter().rposition(is_wanted))
    }

    fn short_name_at(&self, thing: ThingId) -> Result<Option<usize>, EditError> {
        self.place_of(thing, |part| matches!(part.kind, Kind::Name))
    }

    /// Returns where a name can come in a thing that has none. The macro of Bevy only takes a cached
    /// scene at the start.
    pub(crate) fn first_place(&self, thing: ThingId) -> Result<usize, EditError> {
        let first = self.thing(thing)?.parts.first().map(|part| &part.kind);
        let is_cached = matches!(first, Some(Kind::Scene { cached: true }));
        Ok(usize::from(is_cached))
    }

    /// Whether every value still points to its own thing when this one gets the name.
    fn is_free(&mut self, thing: ThingId, new: &str, old: Option<&str>) -> Result<bool, EditError> {
        if old == Some(new) {
            return Ok(true);
        }
        // A value can also look for a name that no thing has. An earlier name of this thing is its own.
        let is_own = self.short_names(thing)?.iter().any(|own| own == new);
        let known = self.tree.names();
        let is_old_pointed = old.is_some_and(|old| known.is_pointed_to(old));
        // The values that point to the old name come along, and then two things have the new one.
        let is_mixed_up = is_old_pointed && known.other_with(thing, new).is_some();
        Ok((is_own || !known.is_pointed_to(new)) && !is_mixed_up)
    }

    /// Refuses to take a name away that a value needs, or that two things have. Then nobody can say
    /// which of the two a value means.
    fn check_goes(&mut self, thing: ThingId, name: &str) -> Result<(), EditError> {
        let known = self.tree.names();
        if !known.is_pointed_to(name) {
            return Ok(());
        }
        Err(known
            .other_with(thing, name)
            .map_or(EditError::NameIsNeeded(thing), EditError::NameIsTaken))
    }

    /// Checks whether a part can go without a value that then points to nothing.
    pub(crate) fn check_part_goes(&mut self, thing: ThingId, at: usize) -> Result<(), EditError> {
        let part = self.thing(thing)?.parts.get(at);
        let name = part.filter(|part| matches!(part.kind, Kind::Name));
        let Some(name) = name.and_then(name_in) else {
            return Ok(());
        };
        let names = self.short_names(thing)?;
        if names.iter().filter(|own| **own == name).count() > 1 {
            return Ok(());
        }
        self.check_goes(thing, &name)
    }

    /// Writes the name behind `#`, and lets the values follow.
    fn set_short_name(
        &mut self,
        thing: ThingId,
        name: &str,
        old: Option<String>,
    ) -> Result<(), EditError> {
        let old = old.filter(|old| old != name);
        let known = self.tree.names();
        if let Some(old) = &old
            && let Some(other) = known.other_with(thing, old)
            && known.is_pointed_to(old)
        {
            return Err(EditError::NameIsTaken(other));
        }
        let core = format!("#{name}");
        if let Some(at) = self.short_name_at(thing)? {
            self.set_core(thing, at, &core)?;
        } else if let Some(at) = self.place_of(thing, is_name_part)? {
            self.set_core(thing, at, &core)?;
        } else {
            let at = self.first_place(thing)?;
            self.insert_part(thing, at, &core, None)?;
        }
        self.remove_names(thing, is_name_part)?;
        // An earlier name of the same thing can be the new one.
        while let Some(last) = self.short_name_at(thing)?
            && let parts = self.thing(thing)?.parts.iter().take(last)
            && let Some(at) = parts.into_iter().position(|part| {
                matches!(part.kind, Kind::Name) && name_in(part).as_deref() == Some(name)
            })
        {
            self.remove_but_comments(thing, at)?;
        }
        old.map_or(Ok(()), |old| self.point_to(&old, name))
    }

    /// Writes the name in the component `Name`, behind the short one.
    fn set_long_name(&mut self, thing: ThingId, name: &str) -> Result<(), EditError> {
        let short = self.short_name_at(thing)?;
        let value = quote(name);
        if let Some(at) = self.place_of(thing, is_name_part)?
            && short.is_none_or(|short| short < at)
        {
            let key = self.thing(thing)?.parts.get(at).map(Part::key);
            let core = format!("{}({value})", key.as_deref().unwrap_or(NAME));
            return self.set_core(thing, at, &core);
        }
        // The last name counts, so one before the short name would not.
        self.remove_names(thing, is_name_part)?;
        let at = match self.short_name_at(thing)? {
            Some(at) => at.saturating_add(1),
            None => self.first_place(thing)?,
        };
        self.insert_part(thing, at, &format!("{NAME}({value})"), None)
    }

    /// Removes names, and keeps what somebody wrote beside them.
    fn remove_names(
        &mut self,
        thing: ThingId,
        is_wanted: impl Fn(&Part) -> bool,
    ) -> Result<(), EditError> {
        while let Some(at) = self.place_of(thing, &is_wanted)? {
            self.remove_but_comments(thing, at)?;
        }
        Ok(())
    }

    fn point_to(&mut self, old: &str, new: &str) -> Result<(), EditError> {
        for thing in self.tree.names().that_point_to(old) {
            for at in 0..self.thing(thing)?.parts.len() {
                let Some(part) = self.thing(thing)?.parts.get(at) else {
                    continue;
                };
                let found = pointers_in(part).into_iter();
                let found = found.filter(|(name, _)| name == old);
                let places: Vec<_> = found.map(|(_, place)| (place, new.to_owned())).collect();
                if !places.is_empty() {
                    let core = replace_all(part.core(), places);
                    self.set_core(thing, at, &core)?;
                }
            }
        }
        Ok(())
    }
}
