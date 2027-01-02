// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writing the joined scene: the text of the file, with the changes of the open scene in it.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::JoinError;
use super::plan::{Plan, Taken};
use super::values::{Three, plain};
use super::version::{NAME, Row, Spot, Version, group_of, rows_in, unmarked};
use crate::document::{Broken, Document, Kind, ListId, ThingId};
use crate::edit::fields::{self, Style};
use crate::edit::{EditError, Step, Work};
use crate::reload::longest_rise;
use crate::text::{common_indent, reindent};

/// Returns the scene, and the number of each of its things.
pub(super) fn write(
    versions: &Three<Version<'_>>,
    plan: &Plan,
) -> Result<(Document, BTreeMap<ThingId, Row>), JoinError> {
    let [_, _, file] = versions;
    let mut document = Document::read(&file.tree.write())?;
    let here: BTreeSet<Row> = plan.lists.values().flatten().copied().collect();
    let names = find_names(versions, plan, &here);
    // The text is the same, so its things come in the same order.
    let in_file = file.tree.all_of(file.tree.top).into_iter();
    let things = in_file.zip(document.all_things());
    let things = things.filter_map(|(old, new)| Some((file.row(old)?, new)));
    let things: HashMap<Row, ThingId> = things.collect();
    let mut writer = Writer {
        work: Work::start(&mut document.tree),
        versions,
        plan,
        here: &here,
        names,
        things,
        copies: Vec::new(),
    };
    let outcome = writer.write_all();
    let things = writer.things;
    writer.work.finish(outcome)?;
    // The whole scene is read once more, as a file is.
    let text = document.write();
    if Document::read(&text)?.count() != here.len() {
        return Err(EditError::Broken(Broken).into());
    }
    let things = things.into_iter().filter(|(row, _)| here.contains(row));
    Ok((document, things.map(|(row, thing)| (thing, row)).collect()))
}

/// Finds the name behind `#` of every thing in the joined scene.
///
/// Two things can have the same name then. One of them gets a number where a value would find the other one, and where a new
/// thing of the open scene comes to the top.
fn find_names(
    versions: &Three<Version<'_>>,
    plan: &Plan,
    here: &BTreeSet<Row>,
) -> HashMap<Row, String> {
    let [start, yours, file] = versions;
    let mut names: HashMap<Row, String> = HashMap::new();
    let mut by_name: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    let mut from_yours: HashSet<Row> = HashSet::new();
    for row in &plan.in_order(versions) {
        let changes = plan.changes.get(row).into_iter().flatten();
        let mut changes = changes.filter(|change| change.group == NAME);
        let is_own = !file.has(*row) || changes.any(|change| change.is_from_yours(plan, *row));
        let version = if is_own { yours } else { file };
        if let Some(name) = version.short_name(*row) {
            by_name.entry(name.clone()).or_default().push(*row);
            names.insert(*row, name);
            if is_own {
                from_yours.insert(*row);
            }
        }
    }
    let pointed = here.iter().flat_map(|row| points_to(versions, plan, *row));
    let pointed: HashSet<Row> = pointed.collect();
    // A value that points to nobody must not find a new thing.
    let gone = pointed.iter().filter(|row| !here.contains(*row));
    let gone = gone.filter_map(|row| versions.iter().find_map(|it| it.short_name(*row)));
    let gone: HashSet<String> = gone.collect();
    let mut taken: HashSet<String> = by_name.keys().cloned().collect();
    for (name, mut rows) in by_name {
        let mut renamed: Vec<Row> = Vec::new();
        if gone.contains(&name) {
            renamed.extend(rows.extract_if(.., |row| !start.has(*row)));
        }
        // The first thing with a name is the one that a value means.
        while let Some((first, others)) = rows.split_first()
            && others.iter().any(|row| pointed.contains(row))
        {
            if from_yours.contains(first) && !file.has(*first) {
                renamed.push(rows.remove(0));
            } else {
                renamed.extend(rows.extract_if(1.., |row| pointed.contains(row)));
            }
        }
        // As when somebody pastes a thing. The open scene can also have the name twice itself.
        let is_new = |row: &Row| yours.short_name(*row).as_ref() != Some(&name);
        if rows.len() > 1 && rows.iter().any(is_new) {
            let is_at_the_top = |row: Row| !file.has(row) && yours.owner(row).is_none();
            renamed.extend(rows.extract_if(.., |row| is_at_the_top(*row)));
        }
        for row in renamed {
            let stem = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
            let stem = if stem.is_empty() { &name } else { stem };
            let mut free = (2_u64..).map(|number| format!("{stem}{number}"));
            if let Some(free) = free.find(|name| !taken.contains(name) && !gone.contains(name)) {
                taken.insert(free.clone());
                names.insert(row, free);
            }
        }
    }
    names
}

/// Returns what the values of a thing point to in the joined scene.
fn points_to(versions: &Three<Version<'_>>, plan: &Plan, row: Row) -> Vec<Row> {
    let [_, yours, file] = versions;
    let all = |version: &Version<'_>| -> Vec<Row> {
        let groups = version.groups(row).into_values().flatten();
        groups
            .flat_map(|part| rows_in(&part.core).collect::<Vec<_>>())
            .collect()
    };
    if !file.has(row) {
        return all(yours);
    }
    let mut found = all(file);
    let changes = plan.changes.get(&row).into_iter().flatten();
    for change in changes.filter(|change| change.is_from_yours(plan, row)) {
        let [_, yours, file] = change.texts();
        for gone in file.iter().flat_map(|text| rows_in(text)) {
            if let Some(at) = found.iter().position(|row| *row == gone) {
                found.swap_remove(at);
            }
        }
        found.extend(yours.iter().flat_map(|text| rows_in(text)));
    }
    found
}

struct Writer<'w, 'a> {
    work: Work<'w>,
    versions: &'w Three<Version<'a>>,
    plan: &'w Plan,
    here: &'w BTreeSet<Row>,
    names: HashMap<Row, String>,
    /// The things of the joined scene that are there already.
    things: HashMap<Row, ThingId>,
    /// What came with something else and is there already.
    copies: Vec<ThingId>,
}

impl Writer<'_, '_> {
    fn write_all(&mut self) -> Result<(), EditError> {
        // A thing has its last place before those in it come.
        let mut waiting: Vec<Option<Row>> = vec![None];
        while let Some(owner) = waiting.pop() {
            for (spot, rows) in self.plan.lists_of(self.versions, owner) {
                self.write_list(spot, rows)?;
                waiting.extend(rows.iter().copied().map(Some));
            }
        }
        for row in self.here {
            self.write_parts(*row)?;
        }
        // What is left has nothing in it that stays.
        let gone = self
            .things
            .iter()
            .filter(|(row, _)| !self.here.contains(row));
        let gone = gone
            .map(|(_, thing)| *thing)
            .chain(self.copies.iter().copied());
        let gone: Vec<ThingId> = gone.collect();
        for thing in self.work.tree.in_order(&gone) {
            self.work.detach(thing)?;
        }
        Ok(())
    }

    /// Gives a list its things in their order. Few of them move.
    fn write_list(&mut self, spot: &Spot, rows: &[Row]) -> Result<(), EditError> {
        let [_, _, file] = self.versions;
        if file.lists.get(spot).is_some_and(|order| order == rows) {
            return Ok(());
        }
        let list = match spot.0 {
            None => self.work.tree.top,
            Some(owner) => {
                let owner = *self.things.get(&owner).ok_or(Broken)?;
                let written = rows.iter().find_map(|row| {
                    let mut all = self.versions.iter().rev();
                    let version = all.find(|version| version.spot(*row) == Some(spot))?;
                    version.relationship(*row)
                });
                self.work.list_of(owner, written.unwrap_or(&spot.1))?
            }
        };
        let places = rows.iter().zip(0_usize..);
        let places = places.filter_map(|(row, at)| Some((*self.things.get(row)?, at)));
        let places: HashMap<ThingId, usize> = places.collect();
        let there = self.work.tree.children(list);
        let there = there.filter_map(|thing| Some((thing, *places.get(&thing)?)));
        let there: Vec<(ThingId, usize)> = there.collect();
        let numbers: Vec<usize> = there.iter().map(|(_, place)| *place).collect();
        let stays = longest_rise(&numbers).into_iter();
        let stays: HashSet<ThingId> = stays
            .filter_map(|at| there.get(at).map(|(thing, _)| *thing))
            .collect();
        let mut before = None;
        for row in rows.iter().rev() {
            let thing = match self.things.get(row).copied() {
                Some(thing) => {
                    if !stays.contains(&thing) {
                        let from = self.work.tree.indent_of(thing);
                        self.work.detach(thing)?;
                        let to = self.work.tree.indent_in(list);
                        self.work.shift(thing, &from, &to)?;
                        self.work.insert(thing, list, before)?;
                    }
                    thing
                }
                None => self.bring(*row, list, before)?,
            };
            before = Some(thing);
        }
        Ok(())
    }

    /// Puts a thing of the open scene into the joined one, with everything in it. Those that do not belong there go to
    /// their own places later, or go away.
    fn bring(
        &mut self,
        row: Row,
        list: ListId,
        before: Option<ThingId>,
    ) -> Result<ThingId, EditError> {
        let [_, yours, _] = self.versions;
        let thing = yours.thing(row).ok_or(Broken)?;
        let text = yours.tree.copy(thing);
        let new = self.work.paste_as_it_is(list, before, &text)?;
        let new = *new.first().ok_or(Broken)?;
        let own = yours.tree.with_all_in_it(thing).into_iter();
        for (own, new) in own.zip(self.work.tree.with_all_in_it(new)) {
            let row = yours.row(own).ok_or(Broken)?;
            if let Entry::Vacant(place) = self.things.entry(row) {
                place.insert(new);
            } else {
                self.copies.push(new);
            }
        }
        Ok(new)
    }

    fn name(&self, row: Row) -> Option<String> {
        let name = self.names.get(&row).cloned();
        name.or_else(|| {
            let mut all = self.versions.iter().rev();
            all.find_map(|version| version.short_name(row))
        })
    }

    /// Gives a thing the names of the joined scene, and what the open scene changed about it.
    fn write_parts(&mut self, row: Row) -> Result<(), EditError> {
        let [_, yours, file] = self.versions;
        let thing = *self.things.get(&row).ok_or(Broken)?;
        let version = if file.has(row) { file } else { yours };
        let parts = version.parts(row);
        let last = parts
            .iter()
            .rposition(|part| matches!(part.kind, Kind::Name));
        for (at, part) in parts.iter().enumerate() {
            let new = if Some(at) == last {
                self.names.get(&row).map(|name| format!("#{name}"))
            } else if part.core().contains('#') && !matches!(part.kind, Kind::Name | Kind::List(_))
            {
                Some(unmarked(&version.marked(part), |row| self.name(row)))
            } else {
                None
            };
            if let Some(new) = new.filter(|new| plain(new) != plain(part.core())) {
                self.set(thing, at, &new)?;
            }
        }
        if !(yours.has(row) && file.has(row)) {
            return Ok(());
        }
        for change in self.plan.changes.get(&row).into_iter().flatten() {
            if !change.is_from_yours(self.plan, row) {
                continue;
            }
            match change.yours() {
                Taken::Group(parts) => {
                    let parts = parts
                        .iter()
                        .map(|part| unmarked(&part.core, |row| self.name(row)));
                    let mut parts: Vec<String> = parts.collect();
                    let short = parts.iter_mut().rfind(|part| part.starts_with('#'));
                    if let (Some(short), Some(name)) = (short, self.names.get(&row)) {
                        *short = format!("#{name}");
                    }
                    self.put_group(thing, &change.group, &parts)?;
                }
                Taken::Value(way, value) => {
                    let value = value.map(|value| unmarked(value, |row| self.name(row)));
                    self.set_value(thing, &change.group, way, value.as_deref())?;
                }
            }
        }
        Ok(())
    }

    /// Changes the text of a part. Its lines begin where those of the old one do.
    fn set(&mut self, thing: ThingId, at: usize, core: &str) -> Result<(), EditError> {
        let indent = self.work.tree.part_indent(thing, at);
        let core = reindent(core, &common_indent(core), &indent, self.work.tree.newline);
        self.work.set_core(thing, at, &core)
    }

    fn places_of(&self, thing: ThingId, group: &str) -> Result<Vec<usize>, EditError> {
        let parts = self.work.thing(thing)?.parts.iter().enumerate();
        let parts = parts.filter(|(_, part)| part.list().is_none() && group_of(part) == group);
        Ok(parts.map(|(at, _)| at).collect())
    }

    fn set_value(
        &mut self,
        thing: ThingId,
        group: &str,
        way: &[Step],
        value: Option<&str>,
    ) -> Result<(), EditError> {
        let at = self.places_of(thing, group)?;
        let at = *at.last().ok_or(Broken)?;
        let tree = &self.work.tree;
        let part = self.work.thing(thing)?.parts.get(at).ok_or(Broken)?;
        let core = match value {
            Some(value) => {
                let indent = tree.part_indent(thing, at);
                let style = Style {
                    newline: tree.newline,
                    indent: &indent,
                    unit: &tree.unit,
                };
                fields::set(part.core(), way, value, style)?
            }
            None => fields::clear(part.core(), way, tree.newline)?,
        };
        self.work.set_core(thing, at, &core)
    }

    /// Puts parts in the place of all parts of a group.
    fn put_group(
        &mut self,
        thing: ThingId,
        group: &str,
        parts: &[String],
    ) -> Result<(), EditError> {
        let places = self.places_of(thing, group)?;
        for (at, part) in places.iter().zip(parts) {
            self.set(thing, *at, part)?;
        }
        for at in places.iter().skip(parts.len()).rev() {
            self.work.remove_part(thing, *at)?;
        }
        for part in parts.iter().skip(places.len()) {
            match self.places_of(thing, group)?.last() {
                Some(last) => {
                    let behind = last.saturating_add(1);
                    self.work.insert_part(thing, behind, part, None)?;
                }
                None if group == NAME => {
                    let first = self.work.first_place(thing)?;
                    self.work.insert_part(thing, first, part, None)?;
                }
                None => self.work.put_part(thing, part)?,
            }
        }
        Ok(())
    }
}
