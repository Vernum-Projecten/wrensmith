// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::listing::Entry;
use crate::scan::{Snapshot, Stamp, Why, is_in_another_repository};
use crate::store::State;

/// Why a restore left something as it is now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum WhyKept {
    /// The checkpoint did not have it, although it was there. Nobody knows what it was like.
    NotInCheckpoint,
    /// It changed after its present state was recorded, so nothing would bring that back.
    ChangedMeanwhile,
    /// Something stands in its place that is not recorded, such as an ignored file.
    InTheWay,
    /// Another repository lies there now.
    AnotherRepository,
    /// The system makes no links for this user. Windows asks for its developer mode.
    NoLinks,
}

/// A file or link to put in its place.
#[derive(Clone, Debug)]
pub(super) struct Put {
    pub(super) entry: Entry,
    /// The present file that goes, with what the system said when it was recorded.
    pub(super) replaces: Option<Stamp>,
}

/// Everything that has to happen. The lists are in the order of the names, so a folder comes before
/// what lies in it.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// Files and links that go. A link has no stamp, and is compared with what it was.
    pub(super) remove: BTreeMap<PathBuf, (Entry, Option<Stamp>)>,
    /// Folders that go when nothing is in them.
    pub(super) remove_folders: Vec<PathBuf>,
    pub(super) make_folders: Vec<PathBuf>,
    pub(super) put: BTreeMap<PathBuf, Put>,
    pub(super) kept: Vec<(PathBuf, WhyKept)>,
}

impl Plan {
    /// Compares the state now with the one that is wanted.
    pub(super) fn new(now: &Snapshot, wanted: &State) -> Self {
        let mut plan = Self::default();
        for (path, entry) in &now.entries {
            let then = wanted.entries.get(path);
            if then == Some(entry) {
                continue;
            }
            if then.is_none() && was_left_out(path, &wanted.left_out) {
                if *entry != Entry::Folder {
                    plan.kept.push((path.clone(), WhyKept::NotInCheckpoint));
                }
                continue;
            }
            let stamp = now.stamps.get(path).copied();
            match (entry, then) {
                (Entry::Folder, _) => plan.remove_folders.push(path.clone()),
                // This one is replaced in one step below.
                (Entry::File { .. }, Some(Entry::File { .. })) => {}
                _ => {
                    plan.remove.insert(path.clone(), (entry.clone(), stamp));
                }
            }
        }
        for (path, entry) in &wanted.entries {
            let present = now.entries.get(path);
            if present == Some(entry) {
                continue;
            }
            if is_in_another_repository(path, &now.left_out) {
                if *entry != Entry::Folder {
                    plan.kept.push((path.clone(), WhyKept::AnotherRepository));
                }
                continue;
            }
            if *entry == Entry::Folder {
                plan.make_folders.push(path.clone());
                continue;
            }
            let replaces = match (present, entry) {
                (Some(Entry::File { .. }), Entry::File { .. }) => now.stamps.get(path).copied(),
                _ => None,
            };
            let put = Put {
                entry: entry.clone(),
                replaces,
            };
            plan.put.insert(path.clone(), put);
        }
        plan
    }

    pub(super) fn is_empty(&self) -> bool {
        self.remove.is_empty()
            && self.remove_folders.is_empty()
            && self.make_folders.is_empty()
            && self.put.is_empty()
    }
}

fn was_left_out(path: &Path, left_out: &BTreeMap<PathBuf, Why>) -> bool {
    path.ancestors().any(|above| left_out.contains_key(above))
}
