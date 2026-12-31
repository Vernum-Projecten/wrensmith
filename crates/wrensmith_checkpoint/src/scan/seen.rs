// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use wrensmith_project::{Access, Stamp, save};

use crate::contents::Hash;

/// The form of the file. Another one is read as nothing.
const VERSION: u32 = 1;

/// Remembers the content of files that did not change, so that nobody reads them again.
///
/// Losing it only costs time.
#[derive(Debug, Default)]
pub(crate) struct Seen(BTreeMap<PathBuf, (Stamp, Hash)>);

#[derive(Deserialize, Serialize)]
struct File {
    version: u32,
    files: Vec<(String, Stamp, Hash)>,
}

impl Seen {
    pub(crate) fn open(path: &Path) -> Self {
        // NOTE: our own design; a broken file means that every file is read again.
        let file = fs::read(path)
            .ok()
            .and_then(|bytes| rmp_serde::from_slice::<File>(&bytes).ok())
            .filter(|file| file.version == VERSION);
        let files = file.map_or_default(|file| file.files);
        Self(
            files
                .into_iter()
                .map(|(path, stamp, hash)| (path.into(), (stamp, hash)))
                .collect(),
        )
    }

    pub(crate) fn hash(&self, path: &Path, stamp: &Stamp) -> Option<Hash> {
        let (known, hash) = self.0.get(path)?;
        stamp.is_unchanged_since(known).then_some(*hash)
    }

    /// Lets go of files whose stamp did not tell the truth, so that they are read again.
    pub(crate) fn forget(&mut self, paths: &BTreeSet<PathBuf>) {
        self.0.retain(|path, _| !paths.contains(path));
    }

    /// Keeps the files that cannot change without a new stamp.
    pub(crate) fn save<'a>(
        path: &Path,
        files: impl Iterator<Item = (&'a Path, Stamp, Hash)>,
        now: SystemTime,
    ) {
        let files = files
            .filter(|(_, stamp, _)| stamp.is_settled(now))
            .filter_map(|(path, stamp, hash)| Some((path.to_str()?.to_owned(), stamp, hash)))
            .collect();
        let file = File {
            version: VERSION,
            files,
        };
        let saved = rmp_serde::to_vec(&file).map(|bytes| save(path, &bytes, Access::OnlyUser));
        if !matches!(saved, Ok(Ok(()))) {
            tracing::warn!("the next checkpoint reads every file again");
        }
    }
}
