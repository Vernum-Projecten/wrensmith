// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::trust::OwnFolders;
use wrensmith_project::{Folders, Foreign, ProjectRoot, create_private_folder};

use super::about::{self, About, Match, OldPlace};
use super::copy::copy;
use super::found::{Candidate, Choice, Found, Opened, Unread};
use super::kept::Kept;
use super::{Checkpoints, lock, size_of};
use crate::contents::entries;
use crate::{StoreError, Work};

/// The checkpoints of every project on this computer.
#[derive(Clone, Debug)]
pub struct Stores {
    folder: PathBuf,
}

/// The store of a project, for a list of what takes room and to find earlier checkpoints by hand.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct StoreOf {
    /// The folder of the project, as it was last seen. It can be gone, or on a disk that is not there.
    /// Without one the store is damaged and no longer says whose it is.
    pub project: Option<Foreign<PathBuf>>,
    /// Whether that project still stands there and uses it.
    pub is_in_use: InUse,
    /// How many checkpoints there are.
    pub checkpoints: usize,
    /// When the last one was made, if it can be read.
    pub newest: Option<SystemTime>,
    /// The room that its checkpoints take at most, if everything can be read. A disk such as APFS shares it
    /// with the project, and a copy that a project got after a [`Choice`] shares it with the first store.
    pub bytes: Option<u64>,
    folder: PathBuf,
    number: Option<String>,
}

/// Whether a project still stands in its place and uses its store.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InUse {
    /// It does.
    Yes,
    /// It is gone from there, or it uses another store. It can have moved, and finds its store then.
    No,
    /// Its disk is not connected, or says too little, such as one with FAT. The store does not always say
    /// whose it is either. Take it for one that is in use before you offer to delete it.
    Unknown,
}

/// What came of [`Stores::list`].
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Listed {
    /// The stores of all projects, the newest ones first.
    pub stores: Vec<StoreOf>,
    /// Stores that cannot be read, or that a newer version of the app made. The user can look for a project
    /// that is not in the other list, so show them too.
    pub unread: Vec<Unread>,
}

/// The stores that say something about a project.
#[derive(Debug, Default)]
struct Sorted {
    /// The ones of this project.
    same: Vec<Candidate>,
    /// The ones that possibly belong to it, and have a checkpoint.
    candidates: Vec<Candidate>,
    unread: Vec<Unread>,
    /// The names of those that the user said no to, for this project.
    refused: BTreeSet<String>,
}

fn sort(all: &Path, now: &About) -> Result<Sorted, StoreError> {
    let mut sorted = Sorted::default();
    // NOTE: our own design; one broken store must not keep the others from working.
    let mut cannot_read = |folder, error| {
        tracing::warn!("a store with checkpoints cannot be read");
        sorted.unread.push(Unread::new(folder, error));
    };
    for store in entries(all)?.into_iter().filter(|store| store.is_dir()) {
        let about = match About::open(&store) {
            Ok(Some(about)) => about,
            // Deleting takes this file first, so without a checkpoint it is only a rest.
            Ok(None) if Kept::all(&store).is_ok_and(|ids| ids.is_empty()) => continue,
            Ok(None) => {
                let error = StoreError::Damaged(about::place(&store));
                cannot_read(store, error);
                continue;
            }
            Err(error) => {
                cannot_read(store, error);
                continue;
            }
        };
        let Some(fits) = about.matches(now) else {
            continue;
        };
        let old_place = match fits {
            Match::Same => OldPlace::ThisFolder,
            Match::Perhaps(old_place) => old_place,
        };
        match Candidate::new(store.clone(), &about, old_place) {
            Ok(candidate) if fits == Match::Same => {
                sorted.same.push(candidate);
                sorted.refused.extend(about.refused);
            }
            // One without a checkpoint is not worth a question.
            Ok(candidate) if candidate.checkpoints == 0 => {}
            Ok(candidate) => sorted.candidates.push(candidate),
            Err(error) => cannot_read(store, error),
        }
    }
    Ok(sorted)
}

/// Returns the name of a store in the folder of all.
fn name(store: &Path) -> Option<String> {
    Some(store.file_name()?.to_str()?.to_owned())
}

/// Writes down where the project of a store is now.
fn follow(store: &Path, now: About, work: &Work<'_>) -> Result<(), StoreError> {
    let _store = lock::hold(store, work)?;
    let mut about = About::open(store)?.ok_or(StoreError::Taken)?;
    if about.follow(now) {
        about.save(store)?;
    }
    Ok(())
}

/// Opens the note of a store, if it is still the one of the project that the user saw.
fn seen(store: &Path, number: Option<&str>) -> Result<About, StoreError> {
    let about = About::open(store)?.filter(|about| about.is_number(number));
    about.ok_or(StoreError::Taken)
}

/// Gives a project the store that the user chose, or a copy when it can be the one of another project.
fn give(
    all: &Path,
    store: &Path,
    about: &About,
    now: About,
    work: &Work<'_>,
) -> Result<PathBuf, StoreError> {
    if !about.is_own(&now) {
        return copy(all, store, now, work);
    }
    follow(store, now, work)?;
    Ok(store.to_owned())
}

/// Writes down which stores belong to another project, so that nobody asks about them again.
fn refuse(store: &Path, others: BTreeSet<String>, work: &Work<'_>) -> Result<(), StoreError> {
    let _store = lock::hold(store, work)?;
    let mut about = About::open(store)?.ok_or(StoreError::Taken)?;
    if about.refused != others {
        about.refused = others;
        about.save(store)?;
    }
    Ok(())
}

/// Writes down that the project of a store uses another one.
fn set_aside(store: &Path, work: &Work<'_>) -> Result<(), StoreError> {
    let _store = lock::hold(store, work)?;
    let mut about = About::open(store)?.ok_or(StoreError::Taken)?;
    about.set_aside();
    about.save(store)
}

/// Finds a store without a checkpoint that was made for this place, or makes one.
///
/// A project whose mark is not sure would otherwise get one more each time it opens.
fn empty_store(all: &Path, now: About, work: &Work<'_>) -> Result<PathBuf, StoreError> {
    for store in entries(all)?.into_iter().filter(|store| store.is_dir()) {
        let is_ours =
            About::open(&store).is_ok_and(|about| about.is_some_and(|about| about.is_for(&now)));
        let is_empty = || Kept::all(&store).is_ok_and(|ids| ids.is_empty());
        if is_ours && is_empty() {
            follow(&store, now, work)?;
            return Ok(store);
        }
    }
    new_store(all, &now)
}

fn new_store(all: &Path, about: &About) -> Result<PathBuf, StoreError> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let store = builder
        .prefix("project-")
        .tempdir_in(all)
        .map_err(|source| StoreError::at(all, source))?;
    about.save(store.path())?;
    Ok(store.keep())
}

impl Stores {
    /// Takes the place in the data folder of the app. It makes nothing yet.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            folder: folders.data().join("checkpoints"),
        }
    }

    /// Finds the checkpoints of a project, also when its folder moved on its disk, or makes a place for
    /// them.
    ///
    /// When earlier checkpoints only possibly belong to it, nothing is made and the user has to
    /// [choose](Self::choose). That is so when the project has none of its own yet, and until the user says
    /// that they belong to another one.
    ///
    /// A project without an id is known by its place, its disk and the name of its folder. When all three are
    /// new, for example after a copy to another computer under another name, nothing leads to its
    /// checkpoints and nobody is asked. So a new project without a checkpoint needs a way to
    /// [`Stores::list`], and to [`Choice::ByHand`]. `own` says where the user keeps rules for files that Git ignores.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the data folder cannot be used.
    pub fn open(
        &self,
        root: &ProjectRoot,
        own: &OwnFolders,
        work: &Work<'_>,
    ) -> Result<Opened, StoreError> {
        let all = self.all()?;
        // Two sessions would otherwise make two stores for a new project.
        let _held = lock::hold(&all, work)?;
        let now = About::new(root);
        let Sorted {
            mut same,
            mut candidates,
            unread,
            refused,
        } = sort(&all, &now)?;
        // Two fit when one of them could not be read for a time.
        let used = same.iter().filter(|one| one.checkpoints > 0).count();
        if used == 0 {
            // The user said already that these belong to another project.
            candidates.retain(|one| !name(&one.folder).is_some_and(|name| refused.contains(&name)));
        } else if used == 1 {
            candidates.clear();
        } else {
            candidates.clone_from(&same);
        }
        if !candidates.is_empty() {
            // The one that was used last is the most likely one.
            candidates.sort_by_key(|candidate| Reverse(candidate.newest));
            let found = Found::Choose(candidates);
            return Ok(Opened { found, unread });
        }
        let place = same.iter().position(|one| used == 0 || one.checkpoints > 0);
        let store = if let Some(place) = place {
            let one = same.swap_remove(place);
            for other in same {
                set_aside(&other.folder, work)?;
            }
            follow(&one.folder, now.clone(), work)?;
            one.folder
        } else {
            empty_store(&all, now.clone(), work)?
        };
        let ready = Checkpoints::new(root, &now, own, all, store);
        Ok(Opened {
            found: Found::Ready(Box::new(ready)),
            unread,
        })
    }

    /// Opens the checkpoints that the user chose after [`Found::Choose`], or by hand from
    /// [`Stores::list`].
    ///
    /// No checkpoint is lost by a wrong choice. The project only goes on in a store that was made for the same
    /// folder. From any other one it gets a copy, and the first store stays as it is for its own project. The
    /// contents take no room twice, except on a disk that knows no second name for a file, such as one
    /// with FAT. The first store stays in [`Stores::list`] until somebody deletes it there.
    ///
    /// Two disks with FAT look the same when they are connected one after the other in the same place and
    /// their projects have no id. Then the app takes the second one for the same folder.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Taken`] when the store is not the one of that project any more, and another
    /// [`StoreError`] when the data folder cannot be used or has no room. Nothing is half done then.
    pub fn choose(
        &self,
        root: &ProjectRoot,
        own: &OwnFolders,
        choice: Choice<'_>,
        work: &Work<'_>,
    ) -> Result<Checkpoints, StoreError> {
        let all = self.all()?;
        let _held = lock::hold(&all, work)?;
        let now = About::new(root);
        let store = match choice {
            Choice::StartNew => empty_store(&all, now.clone(), work)?,
            Choice::Use(candidate) => {
                let about = seen(&candidate.folder, candidate.number.as_deref())?;
                if about.matches(&now).is_none() {
                    return Err(StoreError::Taken);
                }
                give(&all, &candidate.folder, &about, now.clone(), work)?
            }
            Choice::ByHand(chosen) => match seen(&chosen.folder, chosen.number.as_deref()) {
                Ok(about) => give(&all, &chosen.folder, &about, now.clone(), work)?,
                // It no longer says whose it is, and its checkpoints can be whole.
                Err(StoreError::Taken | StoreError::Damaged(_)) if chosen.project.is_none() => {
                    copy(&all, &chosen.folder, now.clone(), work)?
                }
                Err(error) => return Err(error),
            },
        };
        // The project has its store by now, so nothing stops the rest of the answer.
        let work = &Work::new(&|_| {}, &|| true);
        // From now on only the chosen one belongs to the project without a question.
        let mut refused = BTreeSet::new();
        for other in entries(&all)?.into_iter().filter(|other| other.is_dir()) {
            let Ok(Some(about)) = About::open(&other) else {
                continue;
            };
            let fits = about.matches(&now).filter(|_| other != store);
            if fits == Some(Match::Same) {
                set_aside(&other, work)?;
            }
            refused.extend(name(&other).filter(|_| fits.is_some()));
        }
        refuse(&store, refused, work)?;
        Ok(Checkpoints::new(root, &now, own, all, store))
    }

    /// Makes the folder of all stores, and returns its path without links, to notice it in a project.
    fn all(&self) -> Result<PathBuf, StoreError> {
        let error = |source| StoreError::at(&self.folder, source);
        create_private_folder(&self.folder).map_err(error)?;
        self.folder.canonicalize().map_err(error)
    }

    /// Lists the stores of all projects, to show what takes room, or to let the user find the checkpoints of
    /// a project that the app does not know again.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the data folder cannot be read.
    pub fn list(&self) -> Result<Listed, StoreError> {
        let mut listed = Listed::default();
        // The same path as when a project opens, so that a choice from this list finds its store again.
        let all = self.folder.canonicalize();
        let all = all.unwrap_or_else(|_missing| self.folder.clone());
        for folder in entries(&all)?.into_iter().filter(|one| one.is_dir()) {
            let read = Kept::all(&folder).map(|ids| (ids, About::open(&folder)));
            let (ids, about) = match read {
                Ok((ids, Ok(None))) if ids.is_empty() => continue,
                Ok((ids, Ok(about))) => (ids, about),
                Ok((ids, Err(StoreError::Damaged(_)))) => (ids, None),
                Ok((_, Err(error))) | Err(error) => {
                    listed.unread.push(Unread::new(folder, error));
                    continue;
                }
            };
            let newest = ids.last().and_then(|id| Kept::open(&folder, *id).ok());
            listed.stores.push(StoreOf {
                project: about.as_ref().and_then(About::folder).map(Foreign::from),
                is_in_use: about.as_ref().map_or(InUse::Unknown, About::is_in_use),
                checkpoints: ids.len(),
                newest: newest.map(|kept| kept.shown().made),
                bytes: size_of(&folder).ok(),
                number: about.and_then(|about| about.number()),
                folder,
            });
        }
        listed.stores.sort_by_key(|store| Reverse(store.newest));
        Ok(listed)
    }

    /// Deletes every checkpoint of a project. Ask the user first, because nothing brings them back.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when another session keeps working on them, or when a file stays.
    pub fn delete(&self, store: &StoreOf, work: &Work<'_>) -> Result<(), StoreError> {
        let error = |source| StoreError::at(&store.folder, source);
        let _all = lock::hold(&self.folder, work)?;
        drop(lock::hold(&store.folder, work)?);
        // Without this file nobody finds the store, so a half one is never used.
        about::remove(&store.folder)?;
        std::fs::remove_dir_all(&store.folder).map_err(error)
    }
}
