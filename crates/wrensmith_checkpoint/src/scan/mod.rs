// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the present state of a project. It starts no program and changes nothing.
//!
//! - `walk`: goes through the folders
//! - `rules`: what Git ignores
//! - `left_out`: what never belongs in a checkpoint, and why
//! - `stamp`: tells whether a file changed without reading it
//! - `seen`: remembers the contents of files that did not change
//! - `read`: reads the files that did

mod left_out;
mod read;
mod rules;
mod seen;
mod stamp;
mod walk;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::{IgnoreRules, Marks};

pub use left_out::{LeftOut, Why};
pub(crate) use left_out::{RESTORING, is_cache};
pub(crate) use seen::Seen;
pub(crate) use stamp::Stamp;

use walk::{Thing, Walk, names, thing};

use crate::contents::Adding;
use crate::listing::Entry;
use crate::{StoreError, Work};

/// The state of a project at one moment.
#[derive(Debug, Default)]
pub(crate) struct Snapshot {
    pub(crate) entries: BTreeMap<PathBuf, Entry>,
    pub(crate) left_out: BTreeMap<PathBuf, Why>,
    /// What the system said about each file when it was read.
    pub(crate) stamps: BTreeMap<PathBuf, Stamp>,
}

/// Where a project lies, and what to know before reading it.
#[derive(Debug)]
pub(crate) struct Place<'a> {
    pub(crate) project: &'a ProjectRoot,
    /// The folder with the checkpoints of all projects.
    pub(crate) all: &'a Path,
    /// The folder with those of this project.
    pub(crate) store: &'a Path,
    pub(crate) rules: &'a IgnoreRules,
    /// The present moment. Without it a file that changed just now is read only once, which is enough
    /// to show something.
    pub(crate) now: Option<SystemTime>,
}

impl Place<'_> {
    fn root(&self) -> &Path {
        self.project.folder()
    }
}

/// Reads a project, and adds its contents to the store when `adding` is there.
///
/// `also` are files that belong in it when they are there, also when a rule leaves them out now.
pub(crate) fn take(
    place: &Place<'_>,
    also: &BTreeSet<&Path>,
    seen: &Seen,
    adding: Option<&mut Adding<'_>>,
    work: &Work<'_>,
) -> Result<Snapshot, StoreError> {
    let which = Marks::of(place.project).folder;
    let mut found = Walk::new(place.root(), place.all, place.rules, work).run()?;
    add_also(place.root(), also, &mut found);
    let mut snapshot = Snapshot {
        left_out: found.left_out,
        ..Snapshot::default()
    };
    let mut files = Vec::new();
    let unsure = on_unsure_disks(place.root(), &found.things);
    for (path, thing) in found.things {
        match thing {
            Thing::Folder { rights } => {
                snapshot.entries.insert(path, Entry::Folder { rights });
            }
            Thing::Link { target, to_folder } => {
                snapshot
                    .entries
                    .insert(path, Entry::Link { target, to_folder });
            }
            Thing::File { stamp, rights } => files.push(read::Wanted {
                known: seen
                    .hash(&path, &stamp)
                    .filter(|_| !path.ancestors().any(|above| unsure.contains(above))),
                path,
                stamp,
                rights,
            }),
        }
    }
    read::read(place, files, adding, &mut snapshot, work)?;
    // Everything in a project that somebody moved away looks as if it had been deleted.
    if Marks::of(place.project).folder == which {
        Ok(snapshot)
    } else {
        Err(StoreError::ProjectMoved)
    }
}

/// Finds the folders of the project where a disk begins that looks like any other one of its kind.
///
/// Another disk can stand there since the last time, with a file of the same name, size and time.
#[cfg(unix)]
fn on_unsure_disks(root: &Path, things: &BTreeMap<PathBuf, Thing>) -> BTreeSet<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;
    let disk = |path: &Path| root.join(path).metadata().ok().map(|found| found.dev());
    let mut disks = BTreeMap::from([(PathBuf::new(), disk(Path::new("")))]);
    let mut unsure = BTreeSet::new();
    let folders = things.iter();
    let folders = folders.filter(|(_, thing)| matches!(thing, Thing::Folder { .. }));
    for (path, _) in folders {
        let own = disk(path);
        let above = path.parent().and_then(|above| disks.get(above));
        if above != Some(&own) {
            let folder = ProjectRoot::open(root.join(path));
            if !folder.is_ok_and(|folder| Marks::of(&folder).is_sure) {
                unsure.insert(path.clone());
            }
        }
        disks.insert(path.clone(), own);
    }
    unsure
}

/// Windows connects a disk in a folder with a kind of link, and we follow none.
#[cfg(windows)]
fn on_unsure_disks(_root: &Path, _things: &BTreeMap<PathBuf, Thing>) -> BTreeSet<PathBuf> {
    BTreeSet::new()
}

/// Remembers what was read, for the next time.
pub(crate) fn remember(file: &Path, snapshot: &Snapshot, now: SystemTime) {
    let files = snapshot.stamps.iter().filter_map(|(path, stamp)| {
        let Some(Entry::File { hash, .. }) = snapshot.entries.get(path) else {
            return None;
        };
        Some((path.as_path(), *stamp, *hash))
    });
    Seen::save(file, files, now);
}

/// Adds files that an earlier checkpoint has and a rule leaves out now. A restore replaces them, so
/// their present state has to be safe first.
///
/// The walk does not go into a folder that is left out as a whole. What never belongs in a checkpoint
/// can lie in there too, so this looks at each name itself.
fn add_also(root: &Path, also: &BTreeSet<&Path>, found: &mut walk::Found) {
    let mut folders = BTreeMap::new();
    for path in also {
        // A secret stays out, also when a checkpoint has something else of that name.
        let is_secret = found.left_out.get(*path) == Some(&Why::Secret);
        if is_secret
            || found.things.contains_key(*path)
            || is_in_another_repository(path, &found.left_out)
        {
            continue;
        }
        let Some(real) = real_place(root, path) else {
            continue;
        };
        if let Some((there, why)) = never(root, &real, &found.things, &mut folders) {
            found.left_out.insert(there, why);
            continue;
        }
        // It can have another name on the disk by now, and then it is there already.
        if real != *path {
            continue;
        }
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        // The disk can take `A` and `a` for one file, and only one of them is there.
        let folder = look_into(root, folder, &mut folders);
        if folder.names.binary_search(&name.to_owned()).is_err() {
            continue;
        }
        let full = root.join(path);
        let Ok(metadata) = full.symlink_metadata() else {
            continue;
        };
        if metadata.is_dir() {
            continue;
        }
        if let Ok(thing) = thing(&full, &metadata) {
            found.left_out.remove(*path);
            found.things.insert((*path).to_owned(), thing);
        }
    }
}

/// A folder that the walk did not go into.
#[derive(Debug)]
struct Unwalked {
    names: Vec<OsString>,
    why: Option<Why>,
}

fn look_into<'a>(
    root: &Path,
    folder: &Path,
    known: &'a mut BTreeMap<PathBuf, Unwalked>,
) -> &'a Unwalked {
    known.entry(folder.to_owned()).or_insert_with(|| {
        let full = root.join(folder);
        let names = names(&full).unwrap_or_default();
        Unwalked {
            why: left_out::by_contents(&full, &names),
            names,
        }
    })
}

/// Finds the first part of a path that is never recorded and that a restore never touches, wherever it
/// lies and whatever the rules say.
fn never(
    root: &Path,
    path: &Path,
    walked: &BTreeMap<PathBuf, Thing>,
    known: &mut BTreeMap<PathBuf, Unwalked>,
) -> Option<(PathBuf, Why)> {
    let mut there = PathBuf::new();
    for part in path.components() {
        let is_first = there.as_os_str().is_empty();
        there.push(part);
        if walked.contains_key(&there) {
            continue;
        }
        let is_folder = root.join(&there).symlink_metadata().ok()?.is_dir();
        let why = left_out::by_name(part.as_os_str(), is_first, is_folder).or_else(|| {
            let why = is_folder.then(|| look_into(root, &there, known).why);
            why.flatten().filter(|why| *why == Why::AnotherRepository)
        });
        if let Some(why) = why {
            return Some((there, why));
        }
    }
    None
}

/// Says whether a path lies in another repository, which a restore never touches.
pub(crate) fn is_in_another_repository(path: &Path, left_out: &BTreeMap<PathBuf, Why>) -> bool {
    path.ancestors().any(|above| {
        matches!(
            left_out.get(above),
            Some(Why::AnotherRepository | Why::History | Why::OfTheApp)
        )
    })
}

/// Looks whether a folder is another repository. One that cannot be read counts as one.
pub(crate) fn is_repository(folder: &Path) -> bool {
    names(folder).map_or(true, |names| {
        left_out::by_contents(folder, &names) == Some(Why::AnotherRepository)
    })
}

/// Returns the path with the names of its folders as they are on the disk, which can take `A` and `a`
/// for one name. Nothing comes back when a folder above it is a link or a file.
pub(crate) fn real_place(root: &Path, path: &Path) -> Option<PathBuf> {
    let mut there = PathBuf::new();
    for part in path.parent()?.components() {
        let next = there.join(part);
        match root.join(&next).symlink_metadata() {
            Ok(found) if found.is_dir() => there = next,
            Ok(_) => return None,
            Err(_) => break,
        }
    }
    let rest = path.strip_prefix(&there).ok()?;
    let real = root.join(&there).canonicalize().ok()?;
    let real = real.strip_prefix(root.canonicalize().ok()?).ok()?;
    Some(real.join(rest))
}

/// Says whether every folder above a path is a real one, and no link that leads elsewhere.
pub(crate) fn has_real_parents(root: &Path, path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .take_while(|above| !above.as_os_str().is_empty())
        .all(|above| {
            root.join(above)
                .symlink_metadata()
                .is_ok_and(|found| found.is_dir())
        })
}
