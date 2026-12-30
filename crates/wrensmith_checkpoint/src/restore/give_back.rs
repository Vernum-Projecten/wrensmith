// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Gives what a crash left in one of our folders a place in the project again.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::{copy_to_new_file, create_private_folder, flush_file, move_to_free_place};

use super::change::is_nothing;
use super::journal::Found;
use super::stage::make_link;
use crate::contents::Hash;
use crate::listing::Entry;
use crate::rights::Rights;
use crate::scan::is_repository;

/// So many names are tried for a file whose place is taken.
const MOST_NAMES: u32 = 1_000;

/// Where something stands again.
#[derive(Debug)]
pub(super) struct Given {
    /// Its path from the folder of the project.
    pub(super) path: PathBuf,
    /// What was copied, when it lies on another disk. The first one still stands in our folder, and
    /// somebody can still write to it.
    pub(super) copied: Option<Entry>,
}

/// Gives a file of the user in our folder a place in the project again.
///
/// It never replaces anything, because nobody knows whether what stands there is recorded. When its own
/// place is taken, it gets a free name in the same folder, or in one above when that folder is no
/// folder any more or belongs to another repository.
pub(super) fn give_back(root: &Path, found: &Found) -> io::Result<Given> {
    let folder = found.path.parent().unwrap_or(Path::new(""));
    let given = |path: PathBuf, copied| Given { path, copied };
    let mut failed = io::Error::from(io::ErrorKind::NotFound);
    if can_take(root, folder) {
        let made = create_private_folder(&root.join(folder));
        match made.and_then(|()| bring(&found.at, &root.join(&found.path))) {
            Ok(copied) => return Ok(given(found.path.clone(), copied)),
            Err(error) => failed = error,
        }
    }
    let there = folder.ancestors().filter(|above| can_take(root, above));
    for above in there.filter(|above| root.join(above).is_dir()) {
        for number in 1..=MOST_NAMES {
            let path = above.join(numbered(&found.path, number));
            match bring(&found.at, &root.join(&path)) {
                Ok(copied) => return Ok(given(path, copied)),
                Err(error) => failed = error,
            }
            if failed.kind() != io::ErrorKind::AlreadyExists {
                break;
            }
        }
    }
    Err(failed)
}

/// Moves something to a free name, or copies it when that is on another disk. Then it says what.
fn bring(at: &Path, to: &Path) -> io::Result<Option<Entry>> {
    match move_to_free_place(at, to) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => copy(at, to).map(Some),
        moved => moved.map(|()| None),
    }
}

/// Copies a file or link to a free name, which gets it only when it is whole.
fn copy(at: &Path, to: &Path) -> io::Result<Entry> {
    if to.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let found = at.symlink_metadata()?;
    if found.is_symlink() {
        // The disks of Windows never come here, so it does not matter where the link leads.
        let target = at.read_link()?;
        make_link(&target, false, to)?;
        return Ok(Entry::Link {
            target: target.as_os_str().into(),
            to_folder: false,
        });
    }
    let folder = to.parent().ok_or(io::ErrorKind::NotFound)?;
    // This end keeps it out of every checkpoint.
    let copy = tempfile::Builder::new()
        .suffix(".wrensmith-tmp")
        .make_in(folder, |path| copy_to_new_file(at, path, || true))?
        .into_temp_path();
    let file = fs::OpenOptions::new().read(true).write(true).open(&copy)?;
    flush_file(&file)?;
    let read = Hash::reading(file, || true)?;
    let (hash, size) = read.ok_or(io::ErrorKind::Interrupted)?;
    fs::set_permissions(&copy, found.permissions())?;
    move_to_free_place(&copy, to)?;
    Ok(Entry::File {
        hash,
        size,
        rights: Rights::of(&found),
    })
}

/// Says whether a file of ours may stand in a folder. One that does not exist yet can be made.
fn can_take(root: &Path, folder: &Path) -> bool {
    let within = folder.ancestors();
    let mut within = within.take_while(|above| !above.as_os_str().is_empty());
    within.all(|above| {
        let full = root.join(above);
        match full.symlink_metadata() {
            Ok(there) => there.is_dir() && !is_repository(&full),
            Err(error) => is_nothing(&error),
        }
    })
}

/// Puts a number before the end of a name, so that the file still opens in the same program.
fn numbered(path: &Path, number: u32) -> OsString {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" {number}"));
    if let Some(end) = path.extension() {
        name.push(".");
        name.push(end);
    }
    name
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test may fail with an assertion or with an error"
)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_never_replaces_and_leaves_the_first_one() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let path = |name: &str| folder.path().join(name);
        fs::write(path("held"), "text")?;
        fs::write(path("taken"), "other")?;
        let taken = copy(&path("held"), &path("taken"));
        assert!(taken.is_err_and(|error| error.kind() == io::ErrorKind::AlreadyExists));
        copy(&path("held"), &path("free"))?;
        for (name, text) in [("held", "text"), ("taken", "other"), ("free", "text")] {
            assert_eq!(fs::read_to_string(path(name))?, text, "{name}");
        }
        assert_eq!(folder.path().read_dir()?.count(), 3);
        Ok(())
    }
}
