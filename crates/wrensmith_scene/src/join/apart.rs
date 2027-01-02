// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What tells two things with the same name apart: what they are in, and their number when that is the same too.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher as _};

use super::version::{Row, Version};

/// How many steps up are looked at. Nobody reads a longer way.
const MOST_STEPS: usize = 8;

/// The place of things that share their name with another one.
pub(super) struct Apart<'v, 'a> {
    version: &'v Version<'a>,
    /// How many steps up it takes, and the number among those that are still the same.
    shared: HashMap<Row, (usize, Option<usize>)>,
}

impl<'v, 'a> Apart<'v, 'a> {
    pub(super) fn new(version: &'v Version<'a>) -> Self {
        let all = version.tree.all_of(version.tree.top).into_iter();
        let all: Vec<Row> = all.filter_map(|thing| version.row(thing)).collect();
        let names: HashMap<Row, u64> = all
            .iter()
            .map(|row| (*row, hash(&version.name(*row))))
            .collect();
        // Each thing has a key for each step: its name, and the names of what it is in.
        let keys = |row: Row| -> [u64; MOST_STEPS] {
            let mut next = Some(row);
            let mut key = 0;
            std::array::from_fn(|_| {
                key = hash(&(key, next.and_then(|row| names.get(&row))));
                next = next.and_then(|row| version.owner(row));
                key
            })
        };
        let mut alike: HashMap<u64, Vec<Row>> = HashMap::new();
        for row in &all {
            let name = names.get(row).copied().unwrap_or_default();
            alike.entry(name).or_default().push(*row);
        }
        let mut shared = HashMap::new();
        for rows in alike.into_values().filter(|rows| rows.len() > 1) {
            let keys: Vec<[u64; MOST_STEPS]> = rows.iter().map(|row| keys(*row)).collect();
            let mut counts: HashMap<(usize, u64), usize> = HashMap::new();
            for (step, key) in keys.iter().flat_map(|keys| keys.iter().enumerate()) {
                let count = counts.entry((step, *key)).or_default();
                *count = count.saturating_add(1);
            }
            let mut numbers: HashMap<u64, usize> = HashMap::new();
            for (row, keys) in rows.iter().zip(&keys) {
                let count = |(step, key): (usize, &u64)| counts.get(&(step, *key)).copied();
                let last = keys.last().copied().unwrap_or_default();
                let left = count((MOST_STEPS.saturating_sub(1), &last)).unwrap_or(1);
                let steps = keys
                    .iter()
                    .enumerate()
                    .position(|at| count(at) == Some(left));
                let number = numbers.entry(last).or_default();
                *number = number.saturating_add(1);
                let number = (left > 1).then_some(*number);
                shared.insert(*row, (steps.unwrap_or_default(), number));
            }
        }
        Self { version, shared }
    }

    pub(super) fn has(&self, row: Row) -> bool {
        self.version.has(row)
    }

    pub(super) fn owner(&self, row: Row) -> Option<Row> {
        self.version.owner(row)
    }

    /// Returns what a thing is in, as far up as it takes, from the outside to the inside.
    pub(super) fn inside(&self, row: Row) -> Option<String> {
        let (steps, _) = self.shared.get(&row)?;
        let owners = std::iter::successors(self.version.owner(row), |row| self.version.owner(*row));
        let names = owners.take(*steps).map(|row| {
            let name = self.version.name(row);
            name.unwrap_or_else(nameless)
        });
        let mut names: Vec<String> = names.collect();
        names.reverse();
        (!names.is_empty()).then(|| names.join(" › "))
    }

    /// Returns the number of a thing among those that nothing else tells apart, counted from 1.
    pub(super) fn number(&self, row: Row) -> Option<usize> {
        self.shared.get(&row)?.1
    }

    /// Returns the name with all of that in one text.
    pub(super) fn whole(&self, row: Row) -> String {
        let name = self.version.name(row).unwrap_or_else(nameless);
        let inside = self
            .inside(row)
            .map_or_default(|inside| format!("{inside} › "));
        let number = self
            .number(row)
            .map_or_default(|number| format!(" ({number})"));
        format!("{inside}{name}{number}")
    }
}

/// Stands for a thing without a name.
fn nameless() -> String {
    "…".to_owned()
}

fn hash(what: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}
