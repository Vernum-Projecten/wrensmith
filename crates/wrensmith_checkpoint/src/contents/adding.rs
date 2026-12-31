// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};

use tempfile::{Builder, NamedTempFile, TempPath};
use wrensmith_project::{
    Access, copy_to_new_file, create_private_folder, flush_file, flush_folder, move_into_place,
    save,
};

use super::{Contents, Hash, LARGE, Line, Spot, entries};
use crate::{StoreError, Work};

/// What one checkpoint adds.
///
/// Without [`Adding::finish`] nothing of it counts, and the next cleaning removes what is left.
#[derive(Debug)]
pub(crate) struct Adding<'a> {
    contents: &'a mut Contents,
    pack: Option<BufWriter<NamedTempFile>>,
    lines: BTreeMap<Hash, Line>,
    offset: u64,
    /// The folders with a new large content.
    folders: BTreeSet<PathBuf>,
}

impl Contents {
    pub(crate) fn adding(&mut self) -> Adding<'_> {
        Adding {
            contents: self,
            pack: None,
            lines: BTreeMap::new(),
            offset: 0,
            folders: BTreeSet::new(),
        }
    }
}

/// Makes a file of the store that has no name yet.
pub(crate) fn nameless(store: &Path) -> Result<NamedTempFile, StoreError> {
    let folder = store.join("unfinished");
    let made = create_private_folder(&folder)
        .and_then(|()| Builder::new().prefix("content-").tempfile_in(&folder));
    made.map_err(|source| StoreError::at(&folder, source))
}

/// Removes what a session left that ended in the middle. Hold the lock for it.
pub(crate) fn clear_unfinished(store: &Path) {
    for path in entries(&store.join("unfinished")).unwrap_or_default() {
        // NOTE: our own design; what stays takes room and does no harm, so it stops nobody.
        if fs::remove_file(&path).is_err() {
            tracing::warn!("a file of an unfinished checkpoint stays");
        }
    }
}

/// Copies a file into the store, without a name. Disks that can do so take no room for it.
///
/// Nothing comes back when `goes_on` said no.
pub(crate) fn copied(
    store: &Path,
    from: &Path,
    goes_on: impl Fn() -> bool,
) -> Result<io::Result<Option<TempPath>>, StoreError> {
    let folder = store.join("unfinished");
    create_private_folder(&folder).map_err(|source| StoreError::at(&folder, source))?;
    // The system only shares the room of a copy when the name is not there yet.
    let copy = Builder::new()
        .prefix("content-")
        .make_in(&folder, |path| copy_to_new_file(from, path, &goes_on));
    match copy {
        Ok(copy) => {
            let is_whole = *copy.as_file();
            let path = copy.into_temp_path();
            Ok(Ok(is_whole.then_some(path)))
        }
        // A full disk is ours, and everything else is about the file of the project.
        Err(error) if error.kind() == io::ErrorKind::StorageFull => Err(StoreError::DiskFull),
        Err(error) => Ok(Err(error)),
    }
}

impl Adding<'_> {
    /// Says whether the store has a content, without reading it.
    pub(crate) fn has(&self, hash: Hash, size: u64) -> bool {
        self.lines.contains_key(&hash) || self.contents.size(hash) == Some(size)
    }

    /// Says whether the store has a content and it is still right. Whoever has the bytes at hand asks
    /// this, because it is the moment to repair a damaged one.
    fn has_whole(&self, hash: Hash, size: u64, work: &Work<'_>) -> Result<bool, StoreError> {
        Ok(self.lines.contains_key(&hash)
            || self.contents.size(hash) == Some(size) && self.contents.is_whole(hash, work)?)
    }

    /// Adds a content from the memory, unless the store has it.
    pub(crate) fn add(
        &mut self,
        hash: Hash,
        bytes: &[u8],
        work: &Work<'_>,
    ) -> Result<(), StoreError> {
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if self.has_whole(hash, size, work)? {
            return Ok(());
        }
        let store = &self.contents.folder;
        let error = |source| StoreError::at(store, source);
        if size >= LARGE {
            let mut file = nameless(store)?;
            file.write_all(bytes).map_err(error)?;
            return self.add_file(hash, size, file.into_temp_path(), work);
        }
        let pack = match &mut self.pack {
            Some(pack) => pack,
            None => self
                .pack
                .insert(BufWriter::with_capacity(1024 * 1024, nameless(store)?)),
        };
        pack.write_all(bytes).map_err(error)?;
        let line = Line {
            hash,
            offset: self.offset,
            size,
        };
        self.offset = self.offset.saturating_add(size);
        self.lines.insert(hash, line);
        Ok(())
    }

    /// Takes a file without a name as a content, unless the store has it.
    pub(crate) fn add_file(
        &mut self,
        hash: Hash,
        size: u64,
        file: TempPath,
        work: &Work<'_>,
    ) -> Result<(), StoreError> {
        if self.has_whole(hash, size, work)? {
            return Ok(());
        }
        let place = self.contents.large(hash);
        let error = |source| StoreError::at(&place, source);
        if let Some(folder) = place.parent() {
            create_private_folder(folder).map_err(error)?;
            self.folders.insert(folder.to_owned());
        }
        // Windows flushes only a file that may be written.
        let opened = fs::OpenOptions::new().read(true).write(true).open(&file);
        opened.and_then(|file| flush_file(&file)).map_err(error)?;
        let from = file.keep().map_err(|kept| error(kept.error))?;
        place_or_remove(&from, &place).map_err(error)?;
        self.contents.broken.remove(&hash);
        Ok(())
    }

    /// Makes everything that was added count. The disk has it when this returns.
    pub(crate) fn finish(mut self) -> Result<(), StoreError> {
        // The names of the large contents have to be on the disk before a checkpoint names them.
        for folder in &self.folders {
            flush_folder(folder);
        }
        if !self.folders.is_empty() {
            flush_folder(&self.contents.folder.join("files"));
            flush_folder(&self.contents.folder);
        }
        let Some(pack) = self.pack.take() else {
            return self.contents.note();
        };
        let number = self.contents.next_pack;
        let place = self.contents.pack(number, "pack");
        write_pack(pack, &place)?;
        let list = self.contents.pack(number, "json");
        let lines: Vec<&Line> = self.lines.values().collect();
        write_list(&list, &lines)?;
        self.contents.next_pack = number.saturating_add(1);
        for (hash, line) in &self.lines {
            let spot = Spot {
                pack: number,
                offset: line.offset,
                size: line.size,
            };
            self.contents.small.insert(*hash, spot);
            self.contents.broken.remove(hash);
        }
        self.contents.note()
    }
}

pub(super) fn write_pack(pack: BufWriter<NamedTempFile>, place: &Path) -> Result<(), StoreError> {
    let error = |source| StoreError::at(place, source);
    if let Some(folder) = place.parent() {
        create_private_folder(folder).map_err(error)?;
    }
    let file = pack
        .into_inner()
        .map_err(|unwritten| error(unwritten.into_error()))?;
    flush_file(file.as_file()).map_err(error)?;
    let (file, from) = file.keep().map_err(|kept| error(kept.error))?;
    drop(file);
    place_or_remove(&from, place).map_err(error)
}

/// Gives a finished file its name. One that gets none would only take room.
fn place_or_remove(from: &Path, place: &Path) -> io::Result<()> {
    let moved = move_into_place(from, place);
    if moved.is_err() {
        drop(fs::remove_file(from));
    }
    moved
}

pub(super) fn write_list(place: &Path, lines: &[&Line]) -> Result<(), StoreError> {
    let text = serde_json::to_vec(lines)
        .map_err(|error| StoreError::at(place, io::Error::other(error)))?;
    save(place, &text, Access::OnlyUser).map_err(|error| StoreError::saving(place, error))
}
