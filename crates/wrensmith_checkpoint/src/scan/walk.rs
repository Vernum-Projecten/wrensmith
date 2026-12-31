// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::Stamp;
use wrensmith_project::trust::IgnoreRules;

use super::Why;
use super::left_out::{by_contents, by_name};
use super::rules::Rules;
use crate::rights::Rights;
use crate::work::Step;
use crate::written::Written;
use crate::{StoreError, Work};

/// What stands somewhere in a project, before anyone reads it.
#[derive(Clone, Debug)]
pub(super) enum Thing {
    File {
        stamp: Stamp,
        rights: Option<Rights>,
    },
    Link {
        target: Written,
        to_folder: bool,
    },
    Folder {
        rights: Option<Rights>,
    },
}

/// Everything in a project that belongs in a checkpoint, and what does not.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub(super) things: BTreeMap<PathBuf, Thing>,
    pub(super) left_out: BTreeMap<PathBuf, Why>,
}

/// A folder that the walk is in.
struct Folder {
    path: PathBuf,
    names: std::vec::IntoIter<OsString>,
    /// How many files with rules counted above it.
    rules_before: usize,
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

    /// Folders can lie in each other thousands deep, so this keeps its own list of the open ones.
    pub(super) fn run(mut self) -> Result<Found, StoreError> {
        let names = names(self.root).map_err(StoreError::Project)?;
        let mut open = vec![self.enter(PathBuf::new(), names)];
        while let Some(folder) = open.last_mut() {
            self.work.check()?;
            let Some(name) = folder.names.next() else {
                self.rules.leave(folder.rules_before);
                open.pop();
                continue;
            };
            let path = folder.path.join(&name);
            match self.look(&path, &name) {
                Ok(None) => {}
                Ok(Some(names)) => {
                    let inner = self.enter(path, names);
                    open.push(inner);
                }
                Err(why) => {
                    self.found.left_out.insert(path, why);
                }
            }
        }
        Ok(self.found)
    }

    fn enter(&mut self, path: PathBuf, names: Vec<OsString>) -> Folder {
        Folder {
            rules_before: self.rules.enter(&self.root.join(&path)),
            path,
            names: names.into_iter(),
        }
    }

    /// Takes in what stands at a path. The names come back when it is a folder to go into.
    fn look(&mut self, path: &Path, name: &OsString) -> Result<Option<Vec<OsString>>, Why> {
        let full = self.root.join(path);
        let found = full.symlink_metadata().map_err(|error| why_not(&error))?;
        let is_first = path.components().count() == 1;
        if let Some(why) = by_name(name, is_first, found.is_dir()) {
            return Err(why);
        }
        if full == self.store {
            return Err(Why::OfTheApp);
        }
        if self.rules.ignore(&full, found.is_dir()) {
            return Err(Why::Ignored);
        }
        if !found.is_dir() {
            self.work.tell(Step::Looking, self.count(), None);
            self.found
                .things
                .insert(path.to_owned(), thing(&full, &found)?);
            return Ok(None);
        }
        let names = names(&full).map_err(|error| why_not(&error))?;
        if let Some(why) = by_contents(&full, &names) {
            return Err(why);
        }
        let rights = Rights::of(&found);
        self.found
            .things
            .insert(path.to_owned(), Thing::Folder { rights });
        Ok(Some(names))
    }

    fn count(&self) -> u64 {
        u64::try_from(self.found.things.len()).unwrap_or(u64::MAX)
    }
}

/// Says why something that was listed cannot be read.
pub(super) fn why_not(error: &io::Error) -> Why {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Why::Vanished,
        _ => Why::Unreadable,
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
        let target = full.read_link().map_err(|error| why_not(&error))?;
        return Ok(Thing::Link {
            target: target.as_os_str().into(),
            to_folder: leads_to_a_folder(found),
        });
    }
    if is_special(found) {
        return Err(Why::NotAFile);
    }
    Ok(Thing::File {
        stamp: Stamp::at(full, found),
        rights: Rights::of(found),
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
