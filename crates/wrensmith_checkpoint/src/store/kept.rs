// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::json;
use crate::StoreError;
use crate::contents::{Hash, entries};
use crate::scan::Why;
use crate::written::Written;

/// The number of a checkpoint in its project. A later one has a higher number.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct CheckpointId(pub(super) u64);

impl fmt::Display for CheckpointId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Why a checkpoint was made.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Cause {
    /// The user asked for it.
    Asked,
    /// A session with an AI tool began.
    Session,
    /// The project went back to this checkpoint, and this was its state before that.
    Restore(CheckpointId),
}

/// Who needs a checkpoint, so that cleaning up leaves it.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum NeededBy {
    /// The user said to keep it.
    User,
    /// This task is not finished yet. The app gives it a name of its own.
    Task(String),
}

/// A recorded state of a project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    /// Its number.
    pub id: CheckpointId,
    /// When it was made.
    pub made: SystemTime,
    /// Why it was made.
    pub cause: Cause,
    /// What the user or the task called it.
    pub label: Option<String>,
    /// How many files and links it has.
    pub files: u64,
    /// How large those files are together. Most of that is shared with other checkpoints.
    pub bytes: u64,
    /// How many files and folders are not in it.
    pub left_out: u64,
    /// Who needs it.
    pub needed_by: BTreeSet<NeededBy>,
}

/// The file of a checkpoint.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Kept {
    version: u32,
    pub(crate) id: CheckpointId,
    /// Milliseconds since 1970.
    made: u64,
    cause: Cause,
    label: Option<String>,
    files: u64,
    bytes: u64,
    left_out: u64,
    needed_by: BTreeSet<NeededBy>,
    /// The content with the list of the first folder.
    pub(crate) list: Hash,
    /// The content with what was left out.
    pub(crate) left_out_list: Hash,
}

const VERSION: u32 = 1;

/// What a new checkpoint is about.
#[derive(Clone, Debug)]
pub(crate) struct NewKept {
    pub(crate) made: SystemTime,
    pub(crate) cause: Cause,
    pub(crate) label: Option<String>,
    pub(crate) needed_by: BTreeSet<NeededBy>,
    pub(crate) files: u64,
    pub(crate) bytes: u64,
    pub(crate) left_out: u64,
    pub(crate) list: Hash,
    pub(crate) left_out_list: Hash,
}

impl Kept {
    pub(crate) fn new(id: CheckpointId, new: NewKept) -> Self {
        let since = new.made.duration_since(UNIX_EPOCH).unwrap_or_default();
        Self {
            version: VERSION,
            id,
            made: u64::try_from(since.as_millis()).unwrap_or(u64::MAX),
            cause: new.cause,
            label: new.label,
            files: new.files,
            bytes: new.bytes,
            left_out: new.left_out,
            needed_by: new.needed_by,
            list: new.list,
            left_out_list: new.left_out_list,
        }
    }

    pub(crate) fn save(&self, store: &Path) -> Result<(), StoreError> {
        json::write(&place(store, self.id), self)
    }

    pub(crate) fn open(store: &Path, id: CheckpointId) -> Result<Self, StoreError> {
        let path = place(store, id);
        let kept: Self = json::read(&path)?.ok_or(StoreError::NoCheckpoint(id))?;
        if kept.version > VERSION {
            Err(StoreError::TooNew(path))
        } else if kept.id == id {
            Ok(kept)
        } else {
            Err(StoreError::Damaged(path))
        }
    }

    /// Lists the checkpoints of a store, the first one first.
    pub(crate) fn all(store: &Path) -> Result<Vec<CheckpointId>, StoreError> {
        let paths = entries(&store.join("checkpoints"))?;
        let numbers = paths.iter().filter_map(|path| {
            let is_ours = path.extension().is_some_and(|end| end == "json");
            path.file_stem()?.to_str()?.parse().ok().filter(|_| is_ours)
        });
        let mut ids: Vec<CheckpointId> = numbers.map(CheckpointId).collect();
        ids.sort_unstable();
        Ok(ids)
    }

    pub(crate) fn remove(store: &Path, id: CheckpointId) -> Result<(), StoreError> {
        let path = place(store, id);
        match fs::remove_file(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Err(StoreError::NoCheckpoint(id))
            }
            Err(source) => Err(StoreError::at(&path, source)),
            Ok(()) => Ok(()),
        }
    }

    pub(crate) fn needed_by(&mut self) -> &mut BTreeSet<NeededBy> {
        &mut self.needed_by
    }

    pub(crate) fn shown(self) -> Checkpoint {
        Checkpoint {
            id: self.id,
            made: UNIX_EPOCH
                .checked_add(Duration::from_millis(self.made))
                .unwrap_or(UNIX_EPOCH),
            cause: self.cause,
            label: self.label,
            files: self.files,
            bytes: self.bytes,
            left_out: self.left_out,
            needed_by: self.needed_by,
        }
    }
}

fn place(store: &Path, id: CheckpointId) -> PathBuf {
    store.join("checkpoints").join(format!("{:06}.json", id.0))
}

/// Turns what was left out into the text that the store keeps. The names of a path stand apart, so
/// that every system reads them.
pub(crate) fn left_out_as_text(left_out: &BTreeMap<PathBuf, Why>) -> Result<Vec<u8>, StoreError> {
    let lines: Vec<(Vec<Written>, Why)> = left_out
        .iter()
        .map(|(path, why)| (path.iter().map(Written::from).collect(), *why))
        .collect();
    serde_json::to_vec(&lines)
        .map_err(|error| StoreError::at(Path::new("list"), io::Error::other(error)))
}

/// Reads it back, or nothing when it is broken.
pub(crate) fn left_out_from_text(bytes: &[u8]) -> Option<BTreeMap<PathBuf, Why>> {
    let lines: Vec<(Vec<Written>, Why)> = serde_json::from_slice(bytes).ok()?;
    let lines = lines.into_iter().map(|(names, why)| {
        let path: Option<PathBuf> = names.iter().map(Written::name).collect();
        Some((path?, why))
    });
    lines.collect()
}
