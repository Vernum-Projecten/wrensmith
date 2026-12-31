// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps each content once, under its SHA-256.
//!
//! A large content is a file of its own in `files`, because a disk such as APFS copies it without
//! taking room. Small ones stand behind each other in a file in `packs`, with a list beside it, because
//! making thousands of files takes minutes when a virus scanner looks at each. Nothing is packed in a
//! way that only we can read.
//!
//! - `hash`: the name of a content
//! - `adding`: what one checkpoint adds, which counts only when it is finished
//! - `sweep`: removes what no checkpoint needs

mod adding;
mod hash;
mod sweep;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub(crate) use adding::{Adding, clear_unfinished, copied};
pub(crate) use hash::Hash;

use crate::store::{read_json, write_json};
use crate::{StoreError, Work};

/// A content of this size or more is a file of its own.
pub(crate) const LARGE: u64 = 256 * 1024;

/// Where a small content stands.
#[derive(Clone, Copy, Debug)]
struct Spot {
    pack: u64,
    offset: u64,
    size: u64,
}

/// A line in the list of a pack.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Line {
    hash: Hash,
    offset: u64,
    size: u64,
}

/// The contents that the finished checkpoints have.
#[derive(Debug)]
pub(crate) struct Contents {
    folder: PathBuf,
    small: BTreeMap<Hash, Spot>,
    next_pack: u64,
    /// Packs whose list cannot be read. They stay, because somebody can still repair them.
    without_list: BTreeSet<u64>,
    /// Contents that turned out to be wrong, until they are written again.
    broken: BTreeSet<Hash>,
    /// Those of them that the store knows already.
    noted: BTreeSet<Hash>,
}

/// The file with the contents that turned out to be wrong. It only saves reading them again.
const DAMAGED: &str = "damaged.json";

impl Contents {
    /// Reads the lists. A pack without a list is from a checkpoint that was never finished.
    ///
    /// What a damaged pack or list had counts as missing, so the next checkpoint writes it again.
    pub(crate) fn open(store: &Path) -> Result<Self, StoreError> {
        // NOTE: our own design; without this list the next look through the store finds them again.
        let noted: BTreeSet<Hash> = read_json(&store.join(DAMAGED))
            .unwrap_or_default()
            .unwrap_or_default();
        let mut contents = Self {
            folder: store.to_owned(),
            small: BTreeMap::new(),
            next_pack: 1,
            without_list: BTreeSet::new(),
            broken: noted.clone(),
            noted,
        };
        for (path, number) in contents.numbered("packs")? {
            contents.next_pack = contents.next_pack.max(number.saturating_add(1));
            if path.extension().is_none_or(|end| end != "json") {
                continue;
            }
            let text = fs::read(&path).map_err(|source| StoreError::at(&path, source))?;
            let Ok(lines) = serde_json::from_slice::<Vec<Line>>(&text) else {
                tracing::warn!("a list of small contents is damaged");
                contents.without_list.insert(number);
                continue;
            };
            let there = contents.pack(number, "pack").metadata();
            let there = there.map_or(0, |found| found.len());
            for line in lines {
                if line.offset.saturating_add(line.size) > there {
                    continue;
                }
                let spot = Spot {
                    pack: number,
                    offset: line.offset,
                    size: line.size,
                };
                contents.small.insert(line.hash, spot);
            }
        }
        Ok(contents)
    }

    /// Lists the files of a folder in the store whose name is a number.
    fn numbered(&self, folder: &str) -> Result<Vec<(PathBuf, u64)>, StoreError> {
        let mut found = Vec::new();
        for path in entries(&self.folder.join(folder))? {
            let name = path.file_stem().and_then(|name| name.to_str());
            if let Some(number) = name.and_then(|name| name.parse().ok()) {
                found.push((path, number));
            }
        }
        found.sort_unstable();
        Ok(found)
    }

    fn pack(&self, number: u64, end: &str) -> PathBuf {
        self.folder.join("packs").join(format!("{number:06}.{end}"))
    }

    fn large(&self, hash: Hash) -> PathBuf {
        let name = hash.to_string();
        let start = name.get(..2).unwrap_or_default();
        self.folder.join("files").join(start).join(&name)
    }

    /// Returns the size of a content, or nothing when the store does not have it.
    pub(crate) fn size(&self, hash: Hash) -> Option<u64> {
        if self.broken.contains(&hash) {
            return None;
        }
        if let Some(spot) = self.small.get(&hash) {
            return Some(spot.size);
        }
        Some(self.large(hash).metadata().ok()?.len())
    }

    /// Reads a content to the end, and says whether it is still what its name says.
    pub(crate) fn is_whole(&self, hash: Hash, work: &Work<'_>) -> Result<bool, StoreError> {
        let read = self.read(hash).ok();
        // A disk that cannot read it any more has lost it too.
        let read = read.and_then(|read| Hash::reading(read, || work.goes_on()).ok());
        match read {
            Some(None) => Err(StoreError::Stopped),
            Some(Some((read, _))) => Ok(read == hash),
            None => Ok(false),
        }
    }

    /// Says that a content is wrong, so the next checkpoint writes it again.
    pub(crate) fn distrust(&mut self, hash: Hash) {
        self.broken.insert(hash);
    }

    /// Looks again at the contents that were wrong once, and forgets the ones that are right or gone.
    ///
    /// Nobody can say that a checkpoint does not need one, because the list that names it can be damaged.
    pub(crate) fn look_again(&mut self, work: &Work<'_>) -> Result<(), StoreError> {
        for hash in self.broken.clone() {
            let is_there = self.small.contains_key(&hash) || self.large(hash).exists();
            if !is_there || self.is_whole(hash, work)? {
                self.broken.remove(&hash);
            }
        }
        self.note()
    }

    /// Writes down which contents are wrong, when that is news.
    pub(crate) fn note(&mut self) -> Result<(), StoreError> {
        if self.broken != self.noted {
            write_json(&self.folder.join(DAMAGED), &self.broken)?;
            self.noted.clone_from(&self.broken);
        }
        Ok(())
    }

    /// Returns the file of a large content, which can be copied as a whole.
    pub(crate) fn file(&self, hash: Hash) -> Option<PathBuf> {
        (!self.small.contains_key(&hash)).then(|| self.large(hash))
    }

    /// Opens a content for reading. Compare the hash of what comes out.
    pub(crate) fn read(&self, hash: Hash) -> Result<Box<dyn Read + Send>, StoreError> {
        let Some(spot) = self.small.get(&hash) else {
            let path = self.large(hash);
            return match File::open(&path) {
                Ok(file) => Ok(Box::new(file)),
                Err(source) if source.kind() == io::ErrorKind::NotFound => {
                    Err(StoreError::Damaged(path))
                }
                Err(source) => Err(StoreError::at(&path, source)),
            };
        };
        let path = self.pack(spot.pack, "pack");
        let opened = File::open(&path).and_then(|mut file| {
            file.seek(SeekFrom::Start(spot.offset))?;
            Ok(file)
        });
        match opened {
            Ok(file) => Ok(Box::new(file.take(spot.size))),
            Err(source) if source.kind() == io::ErrorKind::NotFound => {
                Err(StoreError::Damaged(path))
            }
            Err(source) => Err(StoreError::at(&path, source)),
        }
    }

    /// Reads a whole content that is small enough for the memory, and checks it.
    pub(crate) fn bytes(&self, hash: Hash) -> Result<Vec<u8>, StoreError> {
        let mut bytes = Vec::new();
        let path = self.place(hash);
        self.read(hash)?
            .read_to_end(&mut bytes)
            .map_err(|source| StoreError::at(&path, source))?;
        if Hash::of(&bytes) == hash {
            Ok(bytes)
        } else {
            Err(StoreError::Damaged(path))
        }
    }

    /// Returns the file that a content stands in.
    pub(crate) fn place(&self, hash: Hash) -> PathBuf {
        match self.small.get(&hash) {
            Some(spot) => self.pack(spot.pack, "pack"),
            None => self.large(hash),
        }
    }
}

/// Lists a folder of the store. One that does not exist yet is empty.
pub(crate) fn entries(folder: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let error = |source| StoreError::at(folder, source);
    match folder.read_dir() {
        Ok(entries) => entries
            .map(|entry| Ok(entry.map_err(error)?.path()))
            .collect(),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(error(source)),
    }
}
