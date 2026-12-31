// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Gives a project the checkpoints of another store, and leaves that store as it is.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::{
    copy_to_new_file, create_private_folder, flush_file, flush_folder, move_folder,
};

use super::about::{self, About};
use super::lock;
use crate::contents::entries;
use crate::work::Step;
use crate::{StoreError, Work};

/// The begin of the name of a copy that is not whole yet. The store in it lies one folder further down, so
/// nobody takes it for one.
const HALF: &str = "copy-";

/// Folders with files that nobody changes after they have their name, so two stores can have the same ones.
const FIXED: [&str; 2] = ["files", "packs"];

/// What belongs to the other store alone. What it remembers of the files of its project would be wrong here.
const OWN: [&str; 4] = [about::FILE, "lock", "seen", "unfinished"];

/// Makes a store for `now` with every checkpoint of another one. Hold the lock of all stores.
///
/// Contents get a second name, which takes no room. Only a disk without that, such as one with FAT, needs
/// the room twice.
pub(super) fn copy(
    all: &Path,
    from: &Path,
    mut now: About,
    work: &Work<'_>,
) -> Result<PathBuf, StoreError> {
    clear_half(all)?;
    let _from = lock::hold(from, work)?;
    if let Ok(Some(earlier)) = About::open(from) {
        now.last = earlier.last;
    }
    let error = |source| StoreError::at(all, source);
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let half = builder.prefix(HALF).tempdir_in(all).map_err(error)?;
    let store = half.path().join("store");
    let mut done = 0;
    copy_folder(from, &store, None, &mut done, work)?;
    now.save(&store)?;
    let name = half.path().file_name().and_then(OsStr::to_str);
    let name = name.and_then(|name| name.strip_prefix(HALF));
    let name = name.ok_or_else(|| error(io::ErrorKind::InvalidFilename.into()))?;
    let place = all.join(format!("project-{name}"));
    move_folder(&store, &place).map_err(error)?;
    Ok(place)
}

/// Removes what a copy left when the app ended in the middle.
fn clear_half(all: &Path) -> Result<(), StoreError> {
    for path in entries(all)? {
        let name = path.file_name().and_then(OsStr::to_str);
        // NOTE: our own design; what stays takes room and does no harm, so it stops nobody.
        if name.is_some_and(|name| name.starts_with(HALF)) && fs::remove_dir_all(&path).is_err() {
            tracing::warn!("a half copy of checkpoints stays");
        }
    }
    Ok(())
}

/// Copies a folder. `is_fixed` says whether its files never change, and is not known for the first one.
fn copy_folder(
    from: &Path,
    to: &Path,
    is_fixed: Option<bool>,
    done: &mut u64,
    work: &Work<'_>,
) -> Result<(), StoreError> {
    create_private_folder(to).map_err(|source| StoreError::at(to, source))?;
    for path in entries(from)? {
        work.check()?;
        let Some(name) = path.file_name() else {
            continue;
        };
        // Nothing of ours begins with a dot. The Finder leaves `.DS_Store`, and on a disk with FAT macOS
        // makes `._name` beside a file by itself.
        let is_of_the_system = name.as_encoded_bytes().starts_with(b".");
        if is_of_the_system || is_fixed.is_none() && OWN.iter().any(|own| name == *own) {
            continue;
        }
        let error = |source| StoreError::at(&path, source);
        let found = path.symlink_metadata().map_err(error)?;
        let to = to.join(name);
        if found.is_dir() {
            let is_fixed = is_fixed.unwrap_or_else(|| FIXED.iter().any(|fixed| name == *fixed));
            copy_folder(&path, &to, Some(is_fixed), done, work)?;
        } else if found.is_file() {
            work.tell(Step::Copying, *done, None);
            *done = done.saturating_add(1);
            // Some disks know no second name, or only so many of them.
            let is_linked = is_fixed == Some(true) && fs::hard_link(&path, &to).is_ok();
            if !is_linked && !copy_file(&path, &to, work).map_err(error)? {
                return Err(StoreError::Stopped);
            }
        }
    }
    flush_folder(to);
    Ok(())
}

/// Copies a file, and brings it to the disk. Says `false` when somebody stopped it.
fn copy_file(from: &Path, to: &Path, work: &Work<'_>) -> io::Result<bool> {
    let is_whole = copy_to_new_file(from, to, || work.goes_on())?;
    if is_whole {
        // Windows flushes only a file that may be written.
        flush_file(&fs::OpenOptions::new().read(true).write(true).open(to)?)?;
    }
    Ok(is_whole)
}
