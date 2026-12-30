// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The names of things, for the values that point to them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use wrensmith_bsn::PartKind;
use wrensmith_scene::{Changes, Document, ThingId, ThingView};

/// Which thing each name behind `#` means.
#[derive(Debug, Default)]
pub(super) struct Names {
    holders: HashMap<String, BTreeSet<ThingId>>,
    /// The first thing in the file for each name that several have.
    firsts: HashMap<String, ThingId>,
    of_things: HashMap<ThingId, Vec<String>>,
    /// The things with a value that asks for a name, also for one that no thing has.
    askers: HashMap<String, BTreeSet<ThingId>>,
    /// The names that came or went since the values were made.
    changed: BTreeSet<String>,
}

impl Names {
    /// Returns the thing with this name. When several have it, Bevy takes the first in the file.
    pub(super) fn find(&self, name: &str) -> Option<ThingId> {
        if let Some(first) = self.firsts.get(name) {
            return Some(*first);
        }
        self.holders.get(name)?.first().copied()
    }

    /// Notes that a value of a thing asked for a name.
    pub(super) fn is_asked(&mut self, name: String, by: ThingId) {
        self.askers.entry(name).or_default().insert(by);
    }

    /// Takes the names as they are after some changes.
    pub(super) fn follow(&mut self, document: &Document, changes: &Changes) {
        for thing in &changes.removed {
            self.set(*thing, Vec::new());
        }
        let renamed = changes.parts.iter();
        let renamed = renamed.filter(|changed| changed.keys.iter().any(|key| key == "#"));
        let renamed = renamed.map(|changed| &changed.thing);
        for thing in changes.added.iter().chain(renamed) {
            let names = document.thing(*thing).map(|thing| short_names(&thing));
            self.set(*thing, names.unwrap_or_default());
        }
        self.look_for_firsts(document);
    }

    /// Finds the first of the things with the same name. Any move can change which one that is.
    fn look_for_firsts(&mut self, document: &Document) {
        let several = self.holders.iter().filter(|(_, holders)| holders.len() > 1);
        let mut several: HashMap<&String, &BTreeSet<ThingId>> = several.collect();
        let mut firsts = HashMap::new();
        if !several.is_empty() {
            for thing in document.all_things() {
                for name in self.of_things.get(&thing).into_iter().flatten() {
                    if several.remove(name).is_some() {
                        firsts.insert(name.clone(), thing);
                    }
                }
                if several.is_empty() {
                    break;
                }
            }
        }
        let old = std::mem::replace(&mut self.firsts, firsts);
        let names = old.keys().chain(self.firsts.keys());
        let moved = names.filter(|name| old.get(*name) != self.firsts.get(*name));
        let moved: Vec<String> = moved.cloned().collect();
        for name in moved {
            self.changes(name);
        }
    }

    fn set(&mut self, thing: ThingId, new: Vec<String>) {
        let old = if new.is_empty() {
            self.of_things.remove(&thing)
        } else {
            self.of_things.insert(thing, new.clone())
        };
        for name in old.into_iter().flatten() {
            let Some(holders) = self.holders.get_mut(&name) else {
                continue;
            };
            holders.remove(&thing);
            if holders.is_empty() {
                self.holders.remove(&name);
            }
            self.changes(name);
        }
        for name in new {
            let holders = self.holders.entry(name.clone()).or_default();
            holders.insert(thing);
            self.changes(name);
        }
    }

    fn changes(&mut self, name: String) {
        if self.askers.contains_key(&name) {
            self.changed.insert(name);
        }
    }

    /// Returns the values that have to be made again, because a name came or went. Those that are
    /// new have it right already.
    pub(super) fn pointers_to_follow(
        &mut self,
        document: &Document,
        changes: &Changes,
    ) -> BTreeMap<ThingId, Vec<String>> {
        let mut found = BTreeMap::new();
        if self.changed.is_empty() {
            return found;
        }
        let new: HashSet<&ThingId> = changes.added.iter().collect();
        for name in std::mem::take(&mut self.changed) {
            let Some(askers) = self.askers.get_mut(&name) else {
                continue;
            };
            askers.retain(|thing| document.thing(*thing).is_some());
            for thing in askers.iter().filter(|thing| !new.contains(thing)) {
                let Some(view) = document.thing(*thing) else {
                    continue;
                };
                let points = view.parts().filter(|part| {
                    let text = part.text();
                    text.raw().contains('#') && !text.raw().starts_with('#')
                });
                found.insert(*thing, points.map(|part| part.key().into_raw()).collect());
            }
        }
        found
    }
}

/// Returns the names behind `#`. A name in the component `Name` cannot be pointed to.
fn short_names(thing: &ThingView<'_>) -> Vec<String> {
    let parts = thing.parts();
    let names = parts.filter(|part| part.text().raw().starts_with('#'));
    let names = names.filter_map(|part| match part.read()?.kind {
        PartKind::Name(name) => Some(name.to_owned()),
        _ => None,
    });
    names.collect()
}
