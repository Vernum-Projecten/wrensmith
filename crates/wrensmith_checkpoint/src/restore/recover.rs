// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Goes on without a note that is damaged, and loses nothing that the restore left.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::{
    Foreign, Links, flush_folder, move_to_free_place, numbered, open_real_file,
};

use super::change::is_nothing;
use super::give_back::give_back;
use super::journal::{Journal, is_ours, names_in, number_of, search_all};
use crate::contents::{Hash, entries};
use crate::listing::Entry;
use crate::store::{Kept, Open};
use crate::work::Step;
use crate::written::Written;
use crate::{Checkpoints, RestoreError, StoreError, Work};

/// The name of a text whose own name only the damaged note had. A number comes behind it.
const NAME: &str = "recovered";

/// So many damaged notes stay in a store.
const MOST_NOTES: u32 = 1_000;

/// What came of [`Checkpoints::recover`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct Recovered {
    /// Where the damaged notes are now. Nothing reads them any more, and somebody can still look at them.
    pub notes: Vec<PathBuf>,
    /// Texts that no checkpoint has, and that stand in the project again as `recovered`, `recovered 1` and so on. Only
    /// the note had their own names. One can also be an earlier file that was only half ready.
    pub given_back: Vec<Foreign<PathBuf>>,
    /// Folders in which something of the restore is left, or can be. Show the user where they are and why,
    /// because the names of ours begin with a dot.
    ///
    /// The next checkpoint names one of ours in [`Checkpoints::left_out`] as soon as somebody can look into the
    /// folder around it. Offer this again then.
    pub stays: Vec<Stays>,
}

/// A folder that [`Checkpoints::recover`] leaves as it is.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Stays {
    /// Where it is in the project.
    pub folder: Foreign<PathBuf>,
    /// Why nothing happened to it.
    pub why: WhyStays,
}

/// Why [`Checkpoints::recover`] leaves a folder as it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum WhyStays {
    /// It is ours, and something in it is not ours or cannot be removed.
    HasMore,
    /// It is ours, and can belong to a restore of another project that is not in its place.
    OfAnotherProject,
    /// Nobody could look into it, or take a text out. It is ours, or a folder of the project in which one of
    /// ours can be.
    Closed,
}

impl Stays {
    fn new(folder: PathBuf, why: WhyStays) -> Self {
        Self {
            folder: folder.into(),
            why,
        }
    }
}

/// Who has a store whose note knows a folder of ours.
enum Owner {
    ThisStore,
    /// The project in this folder.
    Project(PathBuf),
    /// Possibly the project in this folder. The disk says too little to know it.
    Perhaps(PathBuf),
    /// A project that is not in its place.
    Missing,
}

/// Who still needs a folder of ours.
enum Whose {
    /// A restore that goes on or waits, here or in another project.
    Restore,
    /// Possibly the restore of a project that is not in its place.
    Unknown,
    Nobody,
}

/// What the checkpoints of a project have.
#[derive(Default)]
struct Recorded {
    files: BTreeSet<Hash>,
    links: BTreeSet<Written>,
}

impl Checkpoints {
    /// Puts damaged notes about restores aside, so that everything works again.
    ///
    /// Offer this after [`StoreError::DamagedNote`], and also when [`Checkpoints::left_out`] names a folder
    /// of ours. The question has to say that a restore stopped and that nobody can finish it. The project is
    /// possibly a mix of two states. The checkpoint with the state before the restore is in the list, with
    /// [`Cause::Restore`](crate::Cause::Restore), and the user can go back to it.
    ///
    /// What the restore left in the project and no checkpoint has gets a place there. Nothing else changes.
    /// A folder on a disk that is not connected is found when the user asks again with the disk.
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`] when a text cannot get a place. The notes stay as they are then.
    pub fn recover(&self, work: &Work<'_>) -> Result<Recovered, RestoreError> {
        let open = self.hold(work)?;
        let root = self.root().folder();
        let (found, closed) = search_all(root, work)?;
        let closed = closed.into_iter();
        let mut recovered = Recovered {
            stays: closed
                .map(|folder| Stays::new(folder, WhyStays::Closed))
                .collect(),
            ..Recovered::default()
        };
        if !found.is_empty() {
            let known = self.known()?;
            // Windows has two ways to write a path, and the stores have this one.
            let real = root
                .canonicalize()
                .map_err(|error| StoreError::at(root, error))?;
            let recorded = self.recorded(&open, work)?;
            for (name, folder) in found
                .iter()
                .flat_map(|(name, folders)| folders.iter().map(move |folder| (name, folder)))
            {
                work.check()?;
                let why = match whose(&real, name, folder, &known) {
                    Whose::Restore => None,
                    Whose::Unknown => Some(WhyStays::OfAnotherProject),
                    Whose::Nobody if root.join(folder).read_dir().is_err() => {
                        Some(WhyStays::Closed)
                    }
                    Whose::Nobody => {
                        let why = empty(root, folder, &open, &recorded, &mut recovered, work)?;
                        let is_gone = || fs::remove_dir(root.join(folder)).is_ok();
                        why.or_else(|| (!is_gone()).then_some(WhyStays::HasMore))
                    }
                };
                let stays = why.map(|why| Stays::new(folder.clone(), why));
                recovered.stays.extend(stays);
            }
        }
        // They go last, so after a crash the question comes again.
        for note in Journal::damaged(self.folder())? {
            recovered.notes.push(put_aside(&note)?);
        }
        flush_folder(self.folder());
        Ok(recovered)
    }

    /// Lists the folders of ours that the notes of all stores know.
    fn known(&self) -> Result<Vec<(Owner, BTreeSet<OsString>)>, StoreError> {
        let stores = entries(self.all())?;
        let known = stores.iter().filter(|store| store.is_dir()).map(|store| {
            let owner = if store.file_name() == self.folder().file_name() {
                Owner::ThisStore
            } else {
                match Self::project_of(store) {
                    Some((folder, true)) => Owner::Project(folder),
                    Some((folder, false)) => Owner::Perhaps(folder),
                    None => Owner::Missing,
                }
            };
            (owner, Journal::known_folders(store))
        });
        Ok(known.collect())
    }

    /// Collects what the checkpoints have. One that cannot be read makes us keep more, and never less.
    fn recorded(&self, open: &Open, work: &Work<'_>) -> Result<Recorded, StoreError> {
        let mut recorded = Recorded::default();
        for id in Kept::all(self.folder())? {
            work.check()?;
            let kept = Kept::open(self.folder(), id);
            let Ok(state) = kept.and_then(|kept| self.state(open, &kept)) else {
                continue;
            };
            for entry in state.entries.into_values() {
                match entry {
                    Entry::File { hash, .. } => drop(recorded.files.insert(hash)),
                    Entry::Link { target, .. } => drop(recorded.links.insert(target)),
                    Entry::Folder { .. } => {}
                }
            }
        }
        Ok(recorded)
    }
}

/// Says who needs a folder of ours.
///
/// Another project can lie in this one or around it. An earlier store of this project and a copy of it in
/// another one know the same folders, and neither of them would give back what is in there.
fn whose(root: &Path, name: &OsStr, folder: &Path, known: &[(Owner, BTreeSet<OsString>)]) -> Whose {
    let full = root.join(folder);
    let owners = known.iter().filter(|(_, names)| names.contains(name));
    let (mut is_of_this_one, mut is_unknown) = (false, false);
    for (owner, _) in owners {
        match owner {
            Owner::ThisStore => return Whose::Restore,
            Owner::Project(at) | Owner::Perhaps(at) if at == root => is_of_this_one = true,
            Owner::Project(at) | Owner::Perhaps(at) if full.starts_with(at) => {
                return Whose::Restore;
            }
            Owner::Project(_) => {}
            Owner::Perhaps(_) | Owner::Missing => is_unknown = true,
        }
    }
    if is_unknown && !is_of_this_one {
        Whose::Unknown
    } else {
        Whose::Nobody
    }
}

/// Takes everything of ours out of a folder of ours, and gives the rest a place in the project.
///
/// Says why something is left in it.
fn empty(
    root: &Path,
    folder: &Path,
    open: &Open,
    recorded: &Recorded,
    recovered: &mut Recovered,
    work: &Work<'_>,
) -> Result<Option<WhyStays>, RestoreError> {
    let Ok(all) = names_in(&root.join(folder)) else {
        return Ok(Some(WhyStays::Closed));
    };
    let wanted = folder.with_file_name(NAME);
    let (mut is_empty, mut is_closed) = (true, false);
    for at in all {
        work.tell(Step::Looking, 0, None);
        let name = at.file_name().and_then(OsStr::to_str).unwrap_or_default();
        if !is_ours(name, usize::MAX) {
            is_empty = false;
            continue;
        }
        // One without a number holds nothing of the project.
        if number_of(name).is_some() && !is_recorded(&at, open, recorded, work)? {
            let given = match give_back(root, &at, &wanted) {
                Err(error) if is_refused(&at, &error) => {
                    is_closed = true;
                    continue;
                }
                given => given.map_err(RestoreError::Prepare)?,
            };
            let paths = given.beside.into_iter().chain([given.path]);
            recovered.given_back.extend(paths.map(Foreign::from));
            if given.copied.is_none() {
                continue;
            }
        }
        // Windows removes a link to a folder only as a folder.
        is_empty &= fs::remove_file(&at)
            .or_else(|_| fs::remove_dir(&at))
            .is_ok();
    }
    Ok(if is_closed {
        Some(WhyStays::Closed)
    } else {
        (!is_empty).then_some(WhyStays::HasMore)
    })
}

/// Says whether a text is still in our folder because nobody may take it out.
fn is_refused(at: &Path, error: &io::Error) -> bool {
    let is_gone = at.symlink_metadata().is_err_and(|error| is_nothing(&error));
    error.kind() == io::ErrorKind::PermissionDenied && !is_gone
}

/// Says whether a checkpoint has this, or whether there is nothing in it.
fn is_recorded(
    at: &Path,
    open: &Open,
    recorded: &Recorded,
    work: &Work<'_>,
) -> Result<bool, StoreError> {
    if let Ok(target) = at.read_link() {
        return Ok(recorded.links.contains(&Written::from(target.as_os_str())));
    }
    let read = open_real_file(at, Links::Refuse).and_then(|file| Hash::reading(file, || true));
    let Ok(Some((hash, size))) = read else {
        return Ok(false);
    };
    Ok(size == 0 || (recorded.files.contains(&hash) && open.contents.is_whole(hash, work)?))
}

fn put_aside(note: &Path) -> Result<PathBuf, StoreError> {
    let mut failed = io::Error::from(io::ErrorKind::AlreadyExists);
    for number in 1..=MOST_NOTES {
        let to = note.with_file_name(numbered(note, number));
        match move_to_free_place(note, &to) {
            Ok(_) => return Ok(to),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => failed = error,
            Err(error) => return Err(StoreError::at(note, error)),
        }
    }
    Err(StoreError::at(note, failed))
}
