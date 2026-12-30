// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Names, and the values that point to them.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use wrensmith_bsn::{
    Fields, Limits, Mistake, PartKind, Related, Sink, Value, ValueKind, is_name, quote, read_into,
    read_part,
};

use super::{EditError, Work};
use crate::document::{Kind, Part, ThingId, Tree, is_name_part, name_in};

/// The type for names, as Bevy registers it.
const NAME: &str = "bevy_ecs::name::Name";

/// Finds the values in a part that point to a thing by its name.
fn references(part: &wrensmith_bsn::Part<'_>) -> Vec<(String, Range<usize>)> {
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

/// Puts other names at some places of a text.
fn replace_all(text: &str, mut places: Vec<(Range<usize>, String)>) -> String {
    places.sort_by_key(|(place, _)| place.start);
    let mut new = text.to_owned();
    for (place, name) in places.into_iter().rev() {
        new.replace_range(place, &name);
    }
    new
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
            self.references.extend(references(&part));
        }
    }

    fn list_starts(&mut self, _: Related<'t>) {
        self.depth = self.depth.saturating_add(1);
    }

    fn list_ends(&mut self, _: usize) {
        self.depth = self.depth.saturating_sub(1);
    }
}

impl Tree {
    /// Goes through the parts of the scene that match.
    fn parts_with<'a>(
        &'a self,
        is_wanted: impl Fn(&Part) -> bool + 'a,
    ) -> impl Iterator<Item = (ThingId, usize, &'a Part)> + 'a {
        let all = self.all_of(self.top).into_iter();
        all.filter_map(|id| Some((id, self.things.get(&id)?)))
            .flat_map(|(id, thing)| {
                let parts = thing.parts.iter().enumerate();
                parts.map(move |(at, part)| (id, at, part))
            })
            .filter(move |(_, _, part)| is_wanted(part))
    }

    /// Returns the names behind `#`.
    fn names(&self) -> BTreeSet<String> {
        let names = self.parts_with(|part| matches!(part.kind, Kind::Name));
        names.filter_map(|(_, _, part)| name_in(part)).collect()
    }

    /// Goes through the values that point to a thing.
    pub(crate) fn pointers(
        &self,
    ) -> impl Iterator<Item = (ThingId, usize, String, Range<usize>)> + '_ {
        let is_wanted = |part: &Part| {
            !matches!(part.kind, Kind::Name | Kind::List(_)) && part.core().contains('#')
        };
        self.parts_with(is_wanted).flat_map(|(thing, at, part)| {
            let part = read_part(part.core(), Limits::default());
            let found = part.map_or_default(|part| references(&part));
            let found = found.into_iter();
            found.map(move |(name, place)| (thing, at, name, place))
        })
    }

    fn pointed_names(&self) -> BTreeSet<String> {
        self.pointers().map(|(_, _, name, _)| name).collect()
    }

    /// Gives the things in a text names that are free, before they come into this scene.
    ///
    /// The values that point to them follow. A name inside a thing only changes when something
    /// points to it, because then it has to be the only one. A value that points to nothing in the
    /// text points to the scene, and stays.
    pub(super) fn with_free_names(&self, text: &str) -> Result<String, Mistake> {
        let mut found = Names::default();
        read_into(text, Limits::default(), &mut found)?;
        if found.things.is_empty() {
            return Ok(text.to_owned());
        }
        let mut taken: BTreeSet<String> = self.names();
        let mut pointed = self.pointed_names();
        pointed.extend(found.references.iter().map(|(name, _)| name.clone()));
        // A new name must mean nothing yet, also not to the text and to a value without its thing.
        let mut known = &taken | &pointed;
        known.extend(found.things.iter().map(|(name, ..)| name.clone()));
        let (mut places, mut renamed) = (Vec::new(), BTreeMap::new());
        for (name, place, is_outer) in &found.things {
            let is_taken = taken.contains(name) && (*is_outer || pointed.contains(name));
            let new = if is_taken {
                let free = free_name(name, &known);
                known.insert(free.clone());
                places.push((place.clone(), free.clone()));
                free
            } else {
                if *is_outer {
                    taken.insert(name.clone());
                }
                name.clone()
            };
            // When the text has a name twice, the first one is meant.
            renamed.entry(name.clone()).or_insert(new);
        }
        for (name, place) in found.references {
            if let Some(new) = renamed.get(&name).filter(|new| **new != name) {
                places.push((place, new.clone()));
            }
        }
        Ok(replace_all(text, places))
    }
}

/// Counts on from a name: `Door`, `Door2`, `Door3`.
fn free_name(name: &str, taken: &BTreeSet<String>) -> String {
    let stem = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
    let stem = if stem.is_empty() { name } else { stem };
    let number = name
        .strip_prefix(stem)
        .and_then(|number| number.parse().ok());
    let mut number: u64 = number.unwrap_or(1);
    loop {
        number = number.saturating_add(1);
        let free = format!("{stem}{number}");
        if !taken.contains(&free) || number == u64::MAX {
            return free;
        }
    }
}

impl Work<'_> {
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
    fn first_place(&self, thing: ThingId) -> Result<usize, EditError> {
        let first = self.thing(thing)?.parts.first().map(|part| &part.kind);
        let is_cached = matches!(first, Some(Kind::Scene { cached: true }));
        Ok(usize::from(is_cached))
    }

    /// Finds another thing with this name behind `#`.
    fn other_with(&self, thing: ThingId, name: &str) -> Option<ThingId> {
        let mut names = self
            .tree
            .parts_with(|part| matches!(part.kind, Kind::Name))
            .filter(|(other, ..)| *other != thing);
        names
            .find(|(_, _, part)| name_in(part).as_deref() == Some(name))
            .map(|(other, ..)| other)
    }

    /// Whether every value still points to its own thing when this one gets the name.
    fn is_free(&self, thing: ThingId, new: &str, old: Option<&str>) -> Result<bool, EditError> {
        if old == Some(new) {
            return Ok(true);
        }
        let pointed = self.tree.pointed_names();
        let is_old_pointed = old.is_some_and(|old| pointed.contains(old));
        // The values that point to the old name come along, and then two things have the new one.
        let is_mixed_up = is_old_pointed && self.other_with(thing, new).is_some();
        // A value can also look for a name that no thing has. An earlier name of this thing is its own.
        let is_own = self.short_names(thing)?.iter().any(|own| own == new);
        Ok((is_own || !pointed.contains(new)) && !is_mixed_up)
    }

    /// Refuses to take a name away that a value needs, or that two things have. Then nobody can say
    /// which of the two a value means.
    fn check_goes(&self, thing: ThingId, name: &str) -> Result<(), EditError> {
        if !self.tree.pointed_names().contains(name) {
            return Ok(());
        }
        Err(self
            .other_with(thing, name)
            .map_or(EditError::NameIsNeeded(thing), EditError::NameIsTaken))
    }

    /// Checks whether a part can go without a value that then points to nothing.
    pub(crate) fn check_part_goes(&self, thing: ThingId, at: usize) -> Result<(), EditError> {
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
        if let Some(old) = &old
            && let Some(other) = self.other_with(thing, old)
            && self.tree.pointed_names().contains(old)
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
        let mut found: BTreeMap<(ThingId, usize), Vec<_>> = BTreeMap::new();
        for (thing, at, name, place) in self.tree.pointers() {
            if name == old {
                let places = found.entry((thing, at)).or_default();
                places.push((place, new.to_owned()));
            }
        }
        for ((thing, at), places) in found {
            let part = self.thing(thing)?.parts.get(at);
            let core = part.map_or_default(Part::core);
            let core = replace_all(core, places);
            self.set_core(thing, at, &core)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_name_counts_on() {
        let taken: BTreeSet<String> = ["Door", "Door2", "A9"].map(Into::into).into();
        assert_eq!(free_name("Door", &taken), "Door3");
        assert_eq!(free_name("Door2", &taken), "Door3");
        assert_eq!(free_name("A9", &taken), "A10");
    }
}
