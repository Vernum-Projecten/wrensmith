// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufWriter, Write as _};
use std::path::Path;

use tempfile::{Builder, NamedTempFile, TempPath};
use wrensmith_project::{Access, create_private_folder, flush_file, move_into_place, save};

use super::{Contents, Hash, LARGE, Line, Spot};
use crate::StoreError;

/// What one checkpoint adds.
///
/// Without [`Adding::finish`] nothing of it counts, and the next cleaning removes what is left.
#[derive(Debug)]
pub(crate) struct Adding<'a> {
    contents: &'a mut Contents,
    pack: Option<BufWriter<NamedTempFile>>,
    lines: BTreeMap<Hash, Line>,
    offset: u64,
}

impl Contents {
    pub(crate) fn adding(&mut self) -> Adding<'_> {
        Adding {
            contents: self,
            pack: None,
            lines: BTreeMap::new(),
            offset: 0,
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

/// Copies a file into the store, without a name. Disks that can do so take no room for it.
pub(crate) fn copied(store: &Path, from: &Path) -> Result<std::io::Result<TempPath>, StoreError> {
    let folder = store.join("unfinished");
    create_private_folder(&folder).map_err(|source| StoreError::at(&folder, source))?;
    // The system only shares the room of a copy when the name is not there yet.
    let copy = Builder::new().prefix("content-").make_in(&folder, |path| {
        fs::copy(from, path)?;
        // It takes the permissions along, and a read-only one could not be removed on Windows.
        make_ours(path)
    });
    match copy {
        Ok(copy) => Ok(Ok(copy.into_temp_path())),
        // A full disk is ours, and everything else is about the file of the project.
        Err(error) if error.kind() == std::io::ErrorKind::StorageFull => Err(StoreError::DiskFull),
        Err(error) => Ok(Err(error)),
    }
}

#[cfg(unix)]
fn make_ours(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(windows)]
fn make_ours(path: &Path) -> std::io::Result<()> {
    let mut permissions = path.metadata()?.permissions();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "on Windows this is one mark, and the folder decides who may write"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions)
}

impl Adding<'_> {
    pub(crate) fn has(&self, hash: Hash, size: u64) -> bool {
        // A large file whose size is wrong is damaged, so it is written again.
        self.lines.contains_key(&hash) || self.contents.size(hash) == Some(size)
    }

    /// Adds a content from the memory, unless the store has it.
    pub(crate) fn add(&mut self, hash: Hash, bytes: &[u8]) -> Result<(), StoreError> {
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if self.has(hash, size) {
            return Ok(());
        }
        let store = &self.contents.folder;
        let error = |source| StoreError::at(store, source);
        if size >= LARGE {
            let mut file = nameless(store)?;
            file.write_all(bytes).map_err(error)?;
            return self.add_file(hash, size, file.into_temp_path());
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
    ) -> Result<(), StoreError> {
        if self.has(hash, size) {
            return Ok(());
        }
        let place = self.contents.large(hash);
        let error = |source| StoreError::at(&place, source);
        if let Some(folder) = place.parent() {
            create_private_folder(folder).map_err(error)?;
        }
        // Windows flushes only a file that may be written.
        let opened = fs::OpenOptions::new().read(true).write(true).open(&file);
        opened.and_then(|file| flush_file(&file)).map_err(error)?;
        let from = file.keep().map_err(|kept| error(kept.error))?;
        move_into_place(&from, &place).map_err(error)
    }

    /// Makes everything that was added count. The disk has it when this returns.
    pub(crate) fn finish(mut self) -> Result<(), StoreError> {
        let Some(pack) = self.pack.take() else {
            return Ok(());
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
        }
        Ok(())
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
    move_into_place(&from, place).map_err(error)
}

pub(super) fn write_list(place: &Path, lines: &[&Line]) -> Result<(), StoreError> {
    let text = serde_json::to_vec(lines)
        .map_err(|error| StoreError::at(place, std::io::Error::other(error)))?;
    save(place, &text, Access::OnlyUser).map_err(|error| StoreError::saving(place, error))
}
