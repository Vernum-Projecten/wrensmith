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

    /// Returns the names behind `#`, with how often each is there.
    fn names(&self) -> BTreeMap<String, usize> {
        let mut names = BTreeMap::new();
        for (_, _, part) in self.parts_with(|part| matches!(part.kind, Kind::Name)) {
            let count: &mut usize = names.entry(name_in(part).unwrap_or_default()).or_default();
            *count = count.saturating_add(1);
        }
        names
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
        let mut taken: BTreeSet<String> = self.names().into_keys().collect();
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
    /// A name that is one word stands behind `#`. Any other text stands in the component `Name`
    /// behind it, as Bevy writes it. The values that point to the thing follow the first kind.
    ///
    /// A value finds its thing by the first kind only. So the edit is refused when that would make
    /// one point to two things, or to none.
    pub(crate) fn rename(&mut self, thing: ThingId, name: Option<&str>) -> Result<(), EditError> {
        let name = name.filter(|name| !name.is_empty());
        let parts = &self.thing(thing)?.parts;
        let short = parts
            .iter()
            .rposition(|part| matches!(part.kind, Kind::Name));
        let long = parts.iter().rposition(is_name_part);
        let old = short.and_then(|at| parts.get(at)).and_then(name_in);
        match name {
            Some(name) if is_name(name) => {
                self.check_name(thing, name, old.as_deref())?;
                self.remove_parts_that(thing, is_name_part)?;
                let core = format!("#{name}");
                let is_only = old
                    .as_ref()
                    .is_some_and(|old| old != name && self.tree.names().get(old) == Some(&1));
                let parts = &self.thing(thing)?.parts;
                let short = parts
                    .iter()
                    .rposition(|part| matches!(part.kind, Kind::Name));
                if let Some(at) = short {
                    self.set_core(thing, at, &core)?;
                } else {
                    // The macro only takes a cached scene at the start.
                    let first = parts.first().map(|part| &part.kind);
                    let at = usize::from(matches!(first, Some(Kind::Scene { cached: true })));
                    self.insert_part(thing, at, &core, None)?;
                }
                if let Some(old) = old.filter(|_| is_only) {
                    self.point_to(&old, name)?;
                }
                Ok(())
            }
            Some(name) => {
                let value = quote(name);
                if let Some(at) = long {
                    let key = self.thing(thing)?.parts.get(at).map(Part::key);
                    let core = format!("{}({value})", key.as_deref().unwrap_or(NAME));
                    return self.set_core(thing, at, &core);
                }
                let at = short.map_or(0, |at| at.saturating_add(1));
                self.insert_part(thing, at, &format!("{NAME}({value})"), None)
            }
            None => {
                let names = self.tree.names();
                let pointed = self.tree.pointed_names();
                let own = parts.iter().filter(|part| matches!(part.kind, Kind::Name));
                let is_needed =
                    |name: String| names.get(&name) == Some(&1) && pointed.contains(&name);
                if own.filter_map(name_in).any(is_needed) {
                    return Err(EditError::NameIsNeeded(thing));
                }
                self.remove_parts_that(thing, |part| {
                    matches!(part.kind, Kind::Name) || is_name_part(part)
                })
            }
        }
    }

    /// Refuses a name of another thing when something points to one of the two.
    fn check_name(&self, thing: ThingId, new: &str, old: Option<&str>) -> Result<(), EditError> {
        if old == Some(new) || !self.tree.names().contains_key(new) {
            return Ok(());
        }
        let pointed = self.tree.pointed_names();
        if pointed.contains(new) || old.is_some_and(|old| pointed.contains(old)) {
            return Err(EditError::NameIsTaken(thing));
        }
        Ok(())
    }

    fn remove_parts_that(
        &mut self,
        thing: ThingId,
        is_wanted: impl Fn(&Part) -> bool,
    ) -> Result<(), EditError> {
        while let Some(at) = self.thing(thing)?.parts.iter().rposition(&is_wanted) {
            self.remove_part(thing, at)?;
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
