// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds the store of a project, and does the work with its checkpoints.
//!
//! - `about`: which project a store belongs to, also after its folder moved
//! - `kept`: the file of one checkpoint
//! - `lock`: lets one session work at a time
//! - `clean`: which checkpoints go away
//! - `json`: small files

mod about;
mod clean;
mod json;
mod kept;
mod lock;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::trust::{IgnoreRules, OwnFolders};
use wrensmith_project::{Folders, Foreign, ProjectRoot, create_private_folder};

use about::About;
pub use clean::Rule;
pub(crate) use json::{read as read_json, write as write_json};
pub(crate) use kept::Kept;
pub use kept::{Cause, Checkpoint, CheckpointId, NeededBy};
use kept::{NewKept, left_out_as_text, left_out_from_text};
use lock::Held;

use crate::contents::{Contents, Hash, entries};
use crate::listing::{self, Entry};
use crate::scan::{self, LeftOut, Place, Seen, Snapshot, Why};
use crate::{StoreError, Work};

/// The checkpoints of every project on this computer.
#[derive(Clone, Debug)]
pub struct Stores {
    folder: PathBuf,
}

/// The store of a project, for a list of what takes room.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoreOf {
    /// The folder of the project, as it was last seen. It can be gone, or on a disk that is not there.
    pub project: Foreign<PathBuf>,
    /// The room that its checkpoints take at most. A disk such as APFS shares it with the project.
    pub bytes: u64,
    folder: PathBuf,
}

/// The checkpoints of one project.
///
/// Several of these can work on the same project, also in another app. They wait for each other.
/// Everything here reads files, so call it from a background task.
#[derive(Debug)]
pub struct Checkpoints {
    root: ProjectRoot,
    all: PathBuf,
    store: PathBuf,
    own: OwnFolders,
}

/// Everything about one state that is needed to bring it back.
#[derive(Debug)]
pub(crate) struct State {
    pub(crate) entries: BTreeMap<PathBuf, Entry>,
    pub(crate) left_out: BTreeMap<PathBuf, Why>,
}

/// A store that nobody else works on.
#[derive(Debug)]
pub(crate) struct Open {
    pub(crate) contents: Contents,
    _held: Held,
}

/// What to call a new checkpoint.
#[derive(Clone, Debug)]
pub struct NewCheckpoint {
    /// The present moment.
    pub now: SystemTime,
    /// Why it is made.
    pub cause: Cause,
    /// A name for the list. Any text will do.
    pub label: Option<String>,
    /// Who needs it, so that it stays until [`Checkpoints::release`].
    pub needed_by: Option<NeededBy>,
}

impl Stores {
    /// Takes the place in the data folder of the app. It makes nothing yet.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            folder: folders.data().join("checkpoints"),
        }
    }

    /// Finds the checkpoints of a project, also when its folder moved, or makes a place for them.
    ///
    /// `own` says where the user keeps rules for files that Git ignores.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the data folder cannot be used.
    pub fn open(
        &self,
        root: &ProjectRoot,
        own: &OwnFolders,
        work: &Work<'_>,
    ) -> Result<Checkpoints, StoreError> {
        create_private_folder(&self.folder)
            .map_err(|source| StoreError::at(&self.folder, source))?;
        // The path without links, to notice it inside a project.
        let all = self.folder.canonicalize();
        let all = all.map_err(|source| StoreError::at(&self.folder, source))?;
        // Two sessions would otherwise make two stores for a new project.
        let _held = lock::hold(&all, work)?;
        let now = About::new(root);
        let mut best = None;
        for store in entries(&all)? {
            // NOTE: our own design; one broken store must not keep the others from working.
            let Ok(Some(about)) = About::open(&store) else {
                continue;
            };
            if let Some(found) = about.matches(&now)
                && best.as_ref().is_none_or(|(known, _, _)| found > *known)
            {
                best = Some((found, store, about));
            }
        }
        let store = if let Some((_, store, mut about)) = best {
            if about.follow(now) {
                let _store = lock::hold(&store, work)?;
                about.last = About::open(&store)?.map_or(about.last, |now| now.last);
                about.save(&store)?;
            }
            store
        } else {
            let mut builder = tempfile::Builder::new();
            #[cfg(unix)]
            builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
            let store = builder
                .prefix("project-")
                .tempdir_in(&all)
                .map_err(|source| StoreError::at(&all, source))?;
            now.save(store.path())?;
            store.keep()
        };
        Ok(Checkpoints {
            root: root.clone(),
            all,
            store,
            own: own.clone(),
        })
    }

    /// Lists the stores of all projects, to show what takes room.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the data folder cannot be read.
    pub fn list(&self) -> Result<Vec<StoreOf>, StoreError> {
        let mut stores = Vec::new();
        for folder in entries(&self.folder)? {
            if let Ok(Some(about)) = About::open(&folder) {
                stores.push(StoreOf {
                    project: about.folder().unwrap_or_default().into(),
                    bytes: size_of(&folder)?,
                    folder,
                });
            }
        }
        Ok(stores)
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

impl Checkpoints {
    /// Records the present state of the project.
    ///
    /// It changes nothing in the project and starts no program. Stopping it leaves no checkpoint.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when there is no checkpoint afterwards.
    pub fn record(&self, new: NewCheckpoint, work: &Work<'_>) -> Result<Checkpoint, StoreError> {
        let mut open = self.hold(work)?;
        let (kept, _) = self.record_in(&mut open, new, &BTreeSet::new(), work)?;
        Ok(kept.shown())
    }

    /// Records, with the files in `also` when they are there, whatever the rules say.
    pub(crate) fn record_in(
        &self,
        open: &mut Open,
        new: NewCheckpoint,
        also: &BTreeSet<&Path>,
        work: &Work<'_>,
    ) -> Result<(Kept, Snapshot), StoreError> {
        let rules = self.own.ignore_rules(&self.root);
        let seen = Seen::open(&self.seen());
        let mut adding = open.contents.adding();
        let snapshot = scan::take(&self.place(&rules), also, &seen, Some(&mut adding), work)?;
        let left_out = left_out_as_text(&snapshot.left_out)?;
        let left_out_list = Hash::of(&left_out);
        adding.add(left_out_list, &left_out)?;
        let list = listing::write(&snapshot.entries, &mut adding)?;
        adding.finish()?;
        work.check()?;
        let mut about =
            About::open(&self.store)?.ok_or_else(|| StoreError::Damaged(self.store.clone()))?;
        let newest = Kept::all(&self.store)?.last().map_or(0, |id| id.0);
        let id = CheckpointId(about.last.max(newest).saturating_add(1));
        about.last = id.0;
        about.save(&self.store)?;
        let kept = Kept::new(
            id,
            NewKept {
                made: new.now,
                cause: new.cause,
                label: new.label,
                needed_by: new.needed_by.into_iter().collect(),
                files: files(&snapshot.entries),
                bytes: snapshot.entries.values().map(size).sum(),
                left_out: u64::try_from(snapshot.left_out.len()).unwrap_or(u64::MAX),
                list,
                left_out_list,
            },
        );
        kept.save(&self.store)?;
        scan::remember(&self.seen(), &snapshot, new.now);
        Ok((kept, snapshot))
    }

    /// Reads the present state without keeping it.
    pub(crate) fn present(&self, work: &Work<'_>) -> Result<Snapshot, StoreError> {
        let rules = self.own.ignore_rules(&self.root);
        let seen = Seen::open(&self.seen());
        scan::take(&self.place(&rules), &BTreeSet::new(), &seen, None, work)
    }

    /// Lists the checkpoints, the newest one first.
    ///
    /// A broken file of one checkpoint does not hide the others, and stands in the second list.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the folder cannot be read.
    pub fn list(&self) -> Result<(Vec<Checkpoint>, Vec<CheckpointId>), StoreError> {
        let (mut found, mut broken) = (Vec::new(), Vec::new());
        for id in Kept::all(&self.store)?.into_iter().rev() {
            match Kept::open(&self.store, id) {
                Ok(kept) => found.push(kept.shown()),
                // It was cleaned up since we saw its name.
                Err(StoreError::NoCheckpoint(_)) => {}
                Err(_) => broken.push(id),
            }
        }
        Ok((found, broken))
    }

    /// Says what a checkpoint does not have, and why.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the checkpoint cannot be read.
    pub fn left_out(&self, id: CheckpointId, work: &Work<'_>) -> Result<Vec<LeftOut>, StoreError> {
        let open = self.hold(work)?;
        let kept = Kept::open(&self.store, id)?;
        Ok(shown(self.state_left_out(&open, &kept)?))
    }

    /// Says what a checkpoint would leave out now, before anyone makes the first one.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the project cannot be read.
    pub fn would_leave_out(&self, work: &Work<'_>) -> Result<Vec<LeftOut>, StoreError> {
        Ok(shown(self.present(work)?.left_out))
    }

    /// Returns a file or the target of a link as it was, to show it beside the present one. Nothing
    /// comes back when the checkpoint has none there.
    ///
    /// Only the first `limit` bytes of a large file come back.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the checkpoint cannot be read.
    pub fn file(
        &self,
        id: CheckpointId,
        path: &Path,
        limit: u64,
        work: &Work<'_>,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        use std::io::Read as _;
        let open = self.hold(work)?;
        let state = self.state(&open, &Kept::open(&self.store, id)?)?;
        match state.entries.get(path) {
            Some(Entry::File { hash, .. }) => {
                let mut bytes = Vec::new();
                let read = open
                    .contents
                    .read(*hash)?
                    .take(limit)
                    .read_to_end(&mut bytes);
                read.map_err(|source| StoreError::at(&open.contents.place(*hash), source))?;
                Ok(Some(bytes))
            }
            Some(Entry::Link { target, .. }) => Ok(target
                .name()
                .map(|target| target.to_string_lossy().into_owned().into_bytes())),
            Some(Entry::Folder) | None => Ok(None),
        }
    }

    /// Returns the room that the checkpoints of this project take at most.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the folder cannot be read.
    pub fn bytes(&self) -> Result<u64, StoreError> {
        size_of(&self.store)
    }

    pub(crate) fn hold(&self, work: &Work<'_>) -> Result<Open, StoreError> {
        let held = lock::hold(&self.store, work)?;
        Ok(Open {
            contents: Contents::open(&self.store)?,
            _held: held,
        })
    }

    pub(crate) fn state(&self, open: &Open, kept: &Kept) -> Result<State, StoreError> {
        Ok(State {
            entries: listing::read(kept.list, &open.contents)?,
            left_out: self.state_left_out(open, kept)?,
        })
    }

    #[expect(
        clippy::unused_self,
        reason = "it belongs to the other ways to read a checkpoint"
    )]
    fn state_left_out(
        &self,
        open: &Open,
        kept: &Kept,
    ) -> Result<BTreeMap<PathBuf, Why>, StoreError> {
        let bytes = open.contents.bytes(kept.left_out_list)?;
        left_out_from_text(&bytes)
            .ok_or_else(|| StoreError::Damaged(open.contents.place(kept.left_out_list)))
    }

    pub(crate) fn root(&self) -> &ProjectRoot {
        &self.root
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.store
    }

    fn seen(&self) -> PathBuf {
        self.store.join("seen")
    }

    fn place<'a>(&'a self, rules: &'a IgnoreRules) -> Place<'a> {
        Place {
            root: self.root.folder(),
            all: &self.all,
            store: &self.store,
            rules,
        }
    }
}

fn shown(left_out: BTreeMap<PathBuf, Why>) -> Vec<LeftOut> {
    let left_out = left_out.into_iter();
    left_out
        .map(|(path, why)| LeftOut {
            path: path.into(),
            why,
        })
        .collect()
}

fn files(entries: &BTreeMap<PathBuf, Entry>) -> u64 {
    let files = entries.values().filter(|entry| **entry != Entry::Folder);
    u64::try_from(files.count()).unwrap_or(u64::MAX)
}

fn size(entry: &Entry) -> u64 {
    match entry {
        Entry::File { size, .. } => *size,
        Entry::Link { .. } | Entry::Folder => 0,
    }
}

fn size_of(folder: &Path) -> Result<u64, StoreError> {
    let mut total = 0_u64;
    let mut waiting = vec![folder.to_owned()];
    while let Some(folder) = waiting.pop() {
        for path in entries(&folder)? {
            // Another session can remove a file in the meantime.
            let Ok(found) = path.symlink_metadata() else {
                continue;
            };
            if found.is_dir() {
                waiting.push(path);
            } else {
                total = total.saturating_add(found.len());
            }
        }
    }
    Ok(total)
}
