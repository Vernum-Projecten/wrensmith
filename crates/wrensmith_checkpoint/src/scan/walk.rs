// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::trust::IgnoreRules;

use super::left_out::{by_contents, by_name};
use super::rules::Rules;
use super::{Stamp, Why};
use crate::work::Step;
use crate::written::Written;
use crate::{StoreError, Work};

/// What stands somewhere in a project, before anyone reads it.
#[derive(Clone, Debug)]
pub(super) enum Thing {
    File { stamp: Stamp, executable: bool },
    Link { target: Written, to_folder: bool },
    Folder,
}

/// Everything in a project that belongs in a checkpoint, and what does not.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub(super) things: BTreeMap<PathBuf, Thing>,
    pub(super) left_out: BTreeMap<PathBuf, Why>,
}

/// Goes through a project, and follows no link.
pub(super) struct Walk<'a> {
    root: &'a Path,
    /// The folder with all checkpoints, which can lie in a project that is a whole home folder.
    store: &'a Path,
    rules: Rules,
    work: &'a Work<'a>,
    found: Found,
}

impl<'a> Walk<'a> {
    pub(super) fn new(
        root: &'a Path,
        store: &'a Path,
        rules: &IgnoreRules,
        work: &'a Work<'a>,
    ) -> Self {
        Self {
            root,
            store,
            rules: Rules::above(rules, root),
            work,
            found: Found::default(),
        }
    }

    pub(super) fn run(mut self) -> Result<Found, StoreError> {
        let names = names(self.root).map_err(StoreError::Project)?;
        self.folder(Path::new(""), names)?;
        Ok(self.found)
    }

    fn folder(&mut self, folder: &Path, names: Vec<OsString>) -> Result<(), StoreError> {
        let before = self.rules.enter(&self.root.join(folder));
        for name in names {
            self.work.check()?;
            let path = folder.join(&name);
            if let Err(why) = self.look(&path, &name)? {
                self.found.left_out.insert(path, why);
            }
        }
        self.rules.leave(before);
        Ok(())
    }

    fn look(&mut self, path: &Path, name: &OsString) -> Result<Result<(), Why>, StoreError> {
        let full = self.root.join(path);
        let found = match full.symlink_metadata() {
            Ok(found) => found,
            // It went away since we saw its name.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Ok(())),
            Err(_) => return Ok(Err(Why::Unreadable)),
        };
        let is_first = path.components().count() == 1;
        if let Some(why) = by_name(name, is_first, found.is_dir()) {
            return Ok(Err(why));
        }
        if full == self.store {
            return Ok(Err(Why::OfTheApp));
        }
        if self.rules.ignore(&full, found.is_dir()) {
            return Ok(Err(Why::Ignored));
        }
        if !found.is_dir() {
            self.work.tell(Step::Looking, self.count(), None);
            return Ok(thing(&full, &found).map(|thing| {
                self.found.things.insert(path.to_owned(), thing);
            }));
        }
        let Ok(names) = names(&full) else {
            return Ok(Err(Why::Unreadable));
        };
        if let Some(why) = by_contents(&full, &names) {
            return Ok(Err(why));
        }
        self.found.things.insert(path.to_owned(), Thing::Folder);
        self.folder(path, names)?;
        Ok(Ok(()))
    }

    fn count(&self) -> u64 {
        u64::try_from(self.found.things.len()).unwrap_or(u64::MAX)
    }
}

/// Lists a folder in the order of the names.
pub(super) fn names(folder: &Path) -> io::Result<Vec<OsString>> {
    let names = folder.read_dir()?.map(|entry| Ok(entry?.file_name()));
    let mut names: Vec<OsString> = names.collect::<io::Result<_>>()?;
    names.sort_unstable();
    Ok(names)
}

/// Says what a file or link is.
pub(super) fn thing(full: &Path, found: &Metadata) -> Result<Thing, Why> {
    if found.is_symlink() {
        let target = full.read_link().map_err(|_error| Why::Unreadable)?;
        return Ok(Thing::Link {
            target: target.as_os_str().into(),
            to_folder: leads_to_a_folder(found),
        });
    }
    if is_special(found) {
        return Err(Why::NotAFile);
    }
    Ok(Thing::File {
        stamp: Stamp::of(found),
        executable: is_executable(found),
    })
}

#[cfg(unix)]
fn is_special(found: &Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt as _;
    let kind = found.file_type();
    kind.is_fifo() || kind.is_socket() || kind.is_block_device() || kind.is_char_device()
}

#[cfg(windows)]
fn is_special(_found: &Metadata) -> bool {
    false
}

/// Windows has two kinds of links, and the other systems have one.
#[cfg(unix)]
fn leads_to_a_folder(_found: &Metadata) -> bool {
    false
}

#[cfg(windows)]
fn leads_to_a_folder(found: &Metadata) -> bool {
    use std::os::windows::fs::FileTypeExt as _;
    found.file_type().is_symlink_dir()
}

#[cfg(unix)]
fn is_executable(found: &Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    found.permissions().mode() & 0o100 != 0
}

#[cfg(windows)]
fn is_executable(_found: &Metadata) -> bool {
    false
}
