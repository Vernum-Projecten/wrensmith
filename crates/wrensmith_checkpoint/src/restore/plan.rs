// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use wrensmith_project::Stamp;

use crate::listing::Entry;
use crate::rights::Rights;
use crate::scan::{Snapshot, Why, is_in_another_repository, real_place};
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
    /// The store has lost its earlier content, or the list of what was in this folder.
    Damaged,
    /// The system does not let go of it, for example because it is locked in the Finder.
    Locked,
}

/// A present file or link that goes, as it was recorded.
#[derive(Clone, Debug)]
pub(super) struct Old {
    pub(super) entry: Entry,
    /// What the system said then. A link has none.
    pub(super) stamp: Option<Stamp>,
}

/// The rights of a folder, now and then.
#[derive(Clone, Copy, Debug)]
pub(super) struct FolderRights {
    pub(super) now: Option<Rights>,
    /// Nothing for a folder that goes. It only gets the present ones back when it stays after all.
    pub(super) then: Option<Rights>,
}

/// A file or link to put in its place.
#[derive(Clone, Debug)]
pub(super) struct Put {
    pub(super) entry: Entry,
    /// The present file that goes.
    pub(super) replaces: Option<Old>,
}

/// Everything that has to happen. The lists are in the order of the names, so a folder comes before
/// what lies in it.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// Files and links that go.
    pub(super) remove: BTreeMap<PathBuf, Old>,
    /// Folders that go when nothing is in them.
    pub(super) remove_folders: Vec<PathBuf>,
    pub(super) make_folders: BTreeMap<PathBuf, Option<Rights>>,
    /// Folders whose rights change, for good or while the restore works in them.
    pub(super) rights: BTreeMap<PathBuf, FolderRights>,
    pub(super) put: BTreeMap<PathBuf, Put>,
    pub(super) kept: Vec<(PathBuf, WhyKept)>,
}

impl Plan {
    /// Compares the state now with the one that is wanted.
    pub(super) fn new(root: &Path, now: &Snapshot, wanted: &State) -> Self {
        let mut plan = Self::default();
        let mut places = Places::new(root, now);
        for (path, entry) in &now.entries {
            let then = wanted.entries.get(path);
            if then == Some(entry) {
                continue;
            }
            if then.is_none() && was_left_out(path, &wanted.left_out) {
                if !entry.is_folder() {
                    plan.kept.push((path.clone(), WhyKept::NotInCheckpoint));
                }
                continue;
            }
            match (entry, then) {
                (Entry::Folder { rights: now }, Some(Entry::Folder { rights: then })) => {
                    let rights = FolderRights {
                        now: *now,
                        then: *then,
                    };
                    plan.rights.insert(path.clone(), rights);
                }
                (Entry::Folder { rights }, _) => {
                    plan.remove_folders.push(path.clone());
                    if rights.is_some_and(|rights| !rights.is_open()) {
                        let rights = FolderRights {
                            now: *rights,
                            then: None,
                        };
                        plan.rights.insert(path.clone(), rights);
                    }
                }
                // This one is replaced in one step below.
                (Entry::File { .. }, Some(Entry::File { .. })) => {}
                _ => {
                    plan.remove.insert(path.clone(), old(now, path, entry));
                }
            }
        }
        for (path, entry) in &wanted.entries {
            let present = now.entries.get(path);
            if present == Some(entry) {
                continue;
            }
            if places.is_in_another_repository(path) {
                if !entry.is_folder() {
                    plan.kept.push((path.clone(), WhyKept::AnotherRepository));
                }
                continue;
            }
            if let Entry::Folder { rights } = entry {
                if !present.is_some_and(Entry::is_folder) {
                    plan.make_folders.insert(path.clone(), *rights);
                }
                continue;
            }
            let replaces = match (present, entry) {
                (Some(present @ Entry::File { .. }), Entry::File { .. }) => {
                    Some(old(now, path, present))
                }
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

    /// Leaves what stands at a path now, because the earlier file cannot come back.
    pub(super) fn leave(&mut self, path: PathBuf, why: WhyKept) {
        self.put.remove(&path);
        // A folder can stand there with files in it.
        self.remove.retain(|other, _| !other.starts_with(&path));
        self.remove_folders
            .retain(|other| !other.starts_with(&path));
        self.kept.push((path, why));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.remove.is_empty()
            && self.remove_folders.is_empty()
            && self.make_folders.is_empty()
            && self.put.is_empty()
            && self.rights.is_empty()
    }

    /// Lists the present files and links that go or are replaced.
    pub(super) fn goes(&self) -> impl Iterator<Item = (&PathBuf, &Old)> {
        let replaced = self.put.iter();
        let replaced = replaced.filter_map(|(path, put)| Some((path, put.replaces.as_ref()?)));
        self.remove.iter().chain(replaced)
    }
}

fn old(now: &Snapshot, path: &Path, entry: &Entry) -> Old {
    Old {
        entry: entry.clone(),
        stamp: now.stamps.get(path).copied(),
    }
}

/// Knows which paths lie in another repository, also when the disk has other letters for them.
struct Places<'a> {
    root: &'a Path,
    now: &'a Snapshot,
    /// The answer for each folder that was looked up on the disk.
    known: BTreeMap<PathBuf, bool>,
}

impl<'a> Places<'a> {
    fn new(root: &'a Path, now: &'a Snapshot) -> Self {
        Self {
            root,
            now,
            known: BTreeMap::new(),
        }
    }

    fn is_in_another_repository(&mut self, path: &Path) -> bool {
        if is_in_another_repository(path, &self.now.left_out) {
            return true;
        }
        let Some(folder) = path.parent() else {
            return false;
        };
        if folder.as_os_str().is_empty() || self.now.entries.contains_key(folder) {
            return false;
        }
        if let Some(known) = self.known.get(folder) {
            return *known;
        }
        let real = real_place(self.root, path);
        let is_in = real.is_some_and(|real| is_in_another_repository(&real, &self.now.left_out));
        self.known.insert(folder.to_owned(), is_in);
        is_in
    }
}

fn was_left_out(path: &Path, left_out: &BTreeMap<PathBuf, Why>) -> bool {
    path.ancestors().any(|above| left_out.contains_key(above))
}
