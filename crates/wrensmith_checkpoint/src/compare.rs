// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::path::PathBuf;

use wrensmith_project::Foreign;

use crate::contents::Hash;
use crate::listing::Entry;
use crate::store::Kept;
use crate::{CheckpointId, Checkpoints, StoreError, Work};

/// What is different in the project since a checkpoint. Every list is in the order of the names.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct Changes {
    /// Files and links that were not there.
    pub added: Vec<Foreign<PathBuf>>,
    /// Files and links that are different now. That can also be who may read or run a file.
    pub changed: Vec<Foreign<PathBuf>>,
    /// Files and links that are gone. They can also be left out now, because a rule changed.
    pub gone: Vec<Foreign<PathBuf>>,
    /// Files that have another name or folder now, with the old path first.
    pub moved: Vec<(Foreign<PathBuf>, Foreign<PathBuf>)>,
}

impl Changes {
    /// Says whether nothing changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn between(then: &BTreeMap<PathBuf, Entry>, now: &BTreeMap<PathBuf, Entry>) -> Self {
        let mut changes = Self::default();
        let mut added: Vec<(&PathBuf, &Entry)> = Vec::new();
        for (path, entry) in now {
            if entry.is_folder() {
                continue;
            }
            match then.get(path) {
                Some(before) if before == entry => {}
                Some(Entry::File { .. } | Entry::Link { .. }) => {
                    changes.changed.push(path.clone().into());
                }
                Some(Entry::Folder { .. }) | None => added.push((path, entry)),
            }
        }
        let mut gone: BTreeMap<Hash, Vec<&PathBuf>> = BTreeMap::new();
        for (path, entry) in then {
            let is_gone = matches!(now.get(path), None | Some(Entry::Folder { .. }));
            match entry {
                Entry::File { hash, size, .. } if is_gone && *size > 0 => {
                    gone.entry(*hash).or_default().push(path);
                }
                Entry::File { .. } | Entry::Link { .. } if is_gone => {
                    changes.gone.push(path.clone().into());
                }
                _ => {}
            }
        }
        for (path, entry) in added {
            let old = match entry {
                Entry::File { hash, .. } => gone.get_mut(hash).and_then(Vec::pop),
                Entry::Link { .. } | Entry::Folder { .. } => None,
            };
            match old {
                Some(old) => changes
                    .moved
                    .push((old.clone().into(), path.clone().into())),
                None => changes.added.push(path.clone().into()),
            }
        }
        let rest = gone.into_values().flatten();
        changes.gone.extend(rest.map(|path| path.clone().into()));
        changes
            .gone
            .sort_by(|one, other| one.raw().cmp(other.raw()));
        changes
    }
}

impl Checkpoints {
    /// Says what changed in the project since a checkpoint. It keeps nothing.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the checkpoint or the project cannot be read.
    pub fn changes_since(&self, id: CheckpointId, work: &Work<'_>) -> Result<Changes, StoreError> {
        let then = {
            let open = self.hold(work)?;
            self.state(&open, &Kept::open(self.folder(), id)?)?
        };
        // Everything in such a folder would look new.
        if !then.damaged.is_empty() {
            return Err(StoreError::Damaged(self.folder().to_owned()));
        }
        let now = self.present(work)?;
        Ok(Changes::between(&then.entries, &now.entries))
    }
}
