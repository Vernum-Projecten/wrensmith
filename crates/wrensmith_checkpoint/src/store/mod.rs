// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds the store of a project, and does the work with its checkpoints.
//!
//! - `about`: which project a store belongs to, also after its folder moved
//! - `kept`: the file of one checkpoint
//! - `look`: whether the contents are still there and right
//! - `lock`: lets one session work at a time
//! - `clean`: which checkpoints go away
//! - `json`: small files

mod about;
mod clean;
mod json;
mod kept;
mod lock;
mod look;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::trust::{IgnoreRules, OwnFolders};
use wrensmith_project::{Folders, Foreign, ProjectRoot, create_private_folder};

pub use about::OldPlace;
use about::{About, Match};
pub use clean::Rule;
pub(crate) use json::{read as read_json, write as write_json};
pub(crate) use kept::Kept;
pub use kept::{Cause, Checkpoint, CheckpointId, NeededBy};
use kept::{NewKept, left_out_as_text, left_out_from_text};
use lock::Held;

use crate::contents::{Contents, Hash, clear_unfinished, entries};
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

/// What came of [`Stores::open`].
#[derive(Debug)]
#[non_exhaustive]
pub struct Opened {
    /// The checkpoints of the project.
    pub found: Found,
    /// Stores that nobody can read. When [`Opened::found`] has no checkpoint, one of these can be the
    /// store of this project, so tell the user. After a repair, open the project again.
    pub unread: Vec<Unread>,
}

/// Which checkpoints belong to a project.
#[derive(Debug)]
pub enum Found {
    /// The checkpoints of this project. A new project has none yet.
    Ready(Box<Checkpoints>),
    /// Earlier checkpoints that possibly belong to this project, the newest one first. Ask the user, and
    /// then [`Stores::choose`].
    Choose(Vec<Candidate>),
}

/// A store that cannot be read, so it is not known whose it is or what it has.
#[derive(Debug)]
#[non_exhaustive]
pub struct Unread {
    /// The folder of the store.
    pub folder: PathBuf,
    /// What is wrong with it. The error names the file.
    pub error: StoreError,
}

/// Checkpoints that possibly belong to a project.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Candidate {
    /// The folder of the project that they were made for.
    pub project: Foreign<PathBuf>,
    /// What stands there now.
    pub old_place: OldPlace,
    /// How many checkpoints there are.
    pub checkpoints: usize,
    /// When the last one was made, if it can be read.
    pub newest: Option<SystemTime>,
    folder: PathBuf,
    number: Option<String>,
}

/// What the user says about a [`Candidate`].
#[derive(Clone, Copy, Debug)]
pub enum Choice<'a> {
    /// It is the same project, so these checkpoints belong to it from now on.
    Use(&'a Candidate),
    /// It is another project. It begins without a checkpoint, and the others stay as they are.
    StartNew,
}

impl Candidate {
    fn new(folder: PathBuf, about: &About, old_place: OldPlace) -> Result<Self, StoreError> {
        let ids = Kept::all(&folder)?;
        let newest = ids.last().and_then(|id| Kept::open(&folder, *id).ok());
        Ok(Self {
            project: about.folder().unwrap_or_default().into(),
            old_place,
            checkpoints: ids.len(),
            newest: newest.map(|kept| kept.shown().made),
            number: about.number(),
            folder,
        })
    }
}

fn checkpoints(root: &ProjectRoot, own: &OwnFolders, all: PathBuf, store: PathBuf) -> Checkpoints {
    Checkpoints {
        root: root.clone(),
        all,
        store,
        own: own.clone(),
    }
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

/// Writes down that the project of a store uses another one.
fn set_aside(store: &Path, work: &Work<'_>) -> Result<(), StoreError> {
    let _store = lock::hold(store, work)?;
    let mut about = About::open(store)?.ok_or(StoreError::Taken)?;
    about.set_aside();
    about.save(store)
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
    pub(crate) id: CheckpointId,
    pub(crate) entries: BTreeMap<PathBuf, Entry>,
    pub(crate) left_out: BTreeMap<PathBuf, Why>,
    /// Folders whose list is damaged. The empty path stands for the list of what was left out.
    pub(crate) damaged: BTreeSet<PathBuf>,
}

impl State {
    /// Stands for a checkpoint of which nobody knows what it had, so everything stays as it is.
    pub(crate) fn unknown(id: CheckpointId) -> Self {
        Self {
            id,
            entries: BTreeMap::new(),
            left_out: BTreeMap::from([(PathBuf::new(), Why::Unreadable)]),
            damaged: BTreeSet::from([PathBuf::new()]),
        }
    }
}

/// A store that nobody else works on.
#[derive(Debug)]
pub(crate) struct Open {
    pub(crate) contents: Contents,
    _held: Held,
}

/// What came of [`Checkpoints::record`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Recorded {
    /// The new checkpoint.
    pub checkpoint: Checkpoint,
    /// Earlier checkpoints that the store no longer has as a whole. What the project still has was
    /// recorded again, and for the rest see [`Checkpoints::restore_without_damaged`].
    pub damaged: Vec<CheckpointId>,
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

    /// Finds the checkpoints of a project, also when its folder moved on its disk, or makes a place for
    /// them.
    ///
    /// When earlier checkpoints only possibly belong to it, nothing is made and the user has to
    /// [choose](Self::choose). `own` says where the user keeps rules for files that Git ignores.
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
        let (mut same, mut candidates, mut unread) = (Vec::new(), Vec::new(), Vec::new());
        // NOTE: our own design; one broken store must not keep the others from working.
        let mut cannot_read = |folder, error| {
            tracing::warn!("a store with checkpoints cannot be read");
            unread.push(Unread { folder, error });
        };
        for store in entries(&all)?.into_iter().filter(|store| store.is_dir()) {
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
            let Some(fits) = about.matches(&now) else {
                continue;
            };
            let old_place = match fits {
                Match::Same => OldPlace::ThisFolder,
                Match::Perhaps(old_place) => old_place,
            };
            match Candidate::new(store.clone(), &about, old_place) {
                Ok(candidate) if fits == Match::Same => same.push(candidate),
                // One without a checkpoint is not worth a question.
                Ok(candidate) if candidate.checkpoints == 0 => {}
                Ok(candidate) => candidates.push(candidate),
                Err(error) => cannot_read(store, error),
            }
        }
        let found = if same.is_empty() && candidates.is_empty() {
            let store = new_store(&all, &now)?;
            Found::Ready(Box::new(checkpoints(root, own, all, store)))
        } else {
            // Two fit when one of them could not be read for a time.
            let used = same.iter().filter(|one| one.checkpoints > 0).count();
            if used > 1 {
                candidates = same;
            } else if let Some(place) = same.iter().position(|one| used == 0 || one.checkpoints > 0)
            {
                let one = same.swap_remove(place);
                for other in same {
                    set_aside(&other.folder, work)?;
                }
                follow(&one.folder, now, work)?;
                let ready = checkpoints(root, own, all, one.folder);
                return Ok(Opened {
                    found: Found::Ready(Box::new(ready)),
                    unread,
                });
            }
            // The one that was used last is the most likely one.
            candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.newest));
            Found::Choose(candidates)
        };
        Ok(Opened { found, unread })
    }

    /// Opens the checkpoints that the user chose after [`Found::Choose`].
    ///
    /// A project whose checkpoints went to another one gets asked the same when it opens again.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Taken`] when the checkpoints belong to somebody else since the question,
    /// and another [`StoreError`] when the data folder cannot be used.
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
            Choice::StartNew => new_store(&all, &now)?,
            Choice::Use(candidate) => {
                let about = About::open(&candidate.folder)?.ok_or(StoreError::Taken)?;
                if !about.is_number(candidate.number.as_deref()) || about.matches(&now).is_none() {
                    return Err(StoreError::Taken);
                }
                follow(&candidate.folder, now.clone(), work)?;
                candidate.folder.clone()
            }
        };
        // From now on only the chosen one belongs to the project without a question.
        for other in entries(&all)?.into_iter().filter(|other| other.is_dir()) {
            let is_same = About::open(&other).is_ok_and(|about| {
                about.is_some_and(|about| about.matches(&now) == Some(Match::Same))
            });
            if is_same && other != store {
                set_aside(&other, work)?;
            }
        }
        Ok(checkpoints(root, own, all, store))
    }

    /// Makes the folder of all stores, and returns its path without links, to notice it in a project.
    fn all(&self) -> Result<PathBuf, StoreError> {
        let error = |source| StoreError::at(&self.folder, source);
        create_private_folder(&self.folder).map_err(error)?;
        self.folder.canonicalize().map_err(error)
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
    /// It changes nothing in the project and starts no program. Stopping it leaves no checkpoint. It also
    /// looks whether the earlier ones are still there, without reading their contents. Only
    /// [`Checkpoints::check`] does that.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when there is no checkpoint afterwards.
    pub fn record(&self, new: NewCheckpoint, work: &Work<'_>) -> Result<Recorded, StoreError> {
        let mut open = self.hold(work)?;
        let (kept, _) = self.record_in(&mut open, new, &BTreeSet::new(), &BTreeSet::new(), work)?;
        // The checkpoint is there already, so nothing stops this look.
        let on = Work::new(&|_| {}, &|| true);
        Ok(Recorded {
            checkpoint: kept.shown(),
            damaged: self.look(&open, &on)?.0,
        })
    }

    /// Records, with the files in `also` when they are there, whatever the rules say. It reads those in
    /// `doubtful` again, also when the system says that they did not change.
    pub(crate) fn record_in(
        &self,
        open: &mut Open,
        new: NewCheckpoint,
        also: &BTreeSet<&Path>,
        doubtful: &BTreeSet<PathBuf>,
        work: &Work<'_>,
    ) -> Result<(Kept, Snapshot), StoreError> {
        let rules = self.own.ignore_rules(&self.root);
        let mut seen = Seen::open(&self.seen());
        seen.forget(doubtful);
        let mut adding = open.contents.adding();
        let snapshot = scan::take(
            &self.place(&rules, Some(new.now)),
            also,
            &seen,
            Some(&mut adding),
            work,
        )?;
        let left_out = left_out_as_text(&snapshot.left_out)?;
        let left_out_list = Hash::of(&left_out);
        adding.add(left_out_list, &left_out, work)?;
        let list = listing::write(&snapshot.entries, &mut adding, work)?;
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
        scan::take(
            &self.place(&rules, None),
            &BTreeSet::new(),
            &seen,
            None,
            work,
        )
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
    /// Returns a [`StoreError`] when the checkpoint cannot be read, or when a file that fits into `limit` is
    /// damaged.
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
        if path.ancestors().any(|above| {
            let is_folder = !above.as_os_str().is_empty();
            is_folder && state.damaged.contains(above)
        }) {
            return Err(StoreError::Damaged(self.store.clone()));
        }
        match state.entries.get(path) {
            // A whole file is compared as well, so nobody takes a damaged one for the earlier state.
            Some(Entry::File { hash, size, .. }) if *size <= limit => {
                open.contents.bytes(*hash).map(Some)
            }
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
            Some(Entry::Folder { .. }) | None => Ok(None),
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
        clear_unfinished(&self.store);
        Ok(Open {
            contents: Contents::open(&self.store)?,
            _held: held,
        })
    }

    /// Reads a checkpoint, as far as the store still has it. Without its first list there is nothing to go
    /// on with.
    ///
    /// Nobody knows what was in a folder whose list is damaged, so that counts as left out.
    pub(crate) fn state(&self, open: &Open, kept: &Kept) -> Result<State, StoreError> {
        let mut listed = match listing::read(kept.list, &open.contents) {
            Err(StoreError::Damaged(_)) => return Err(StoreError::NoList(kept.id)),
            listed => listed?,
        };
        let mut left_out = match self.state_left_out(open, kept) {
            Err(StoreError::Damaged(_)) => {
                listed.damaged.insert(PathBuf::new());
                BTreeMap::new()
            }
            left_out => left_out?,
        };
        let unknown = listed.damaged.iter();
        left_out.extend(unknown.map(|path| (path.clone(), Why::Unreadable)));
        Ok(State {
            id: kept.id,
            entries: listed.entries,
            left_out,
            damaged: listed.damaged,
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

    fn place<'a>(&'a self, rules: &'a IgnoreRules, now: Option<SystemTime>) -> Place<'a> {
        Place {
            project: &self.root,
            all: &self.all,
            store: &self.store,
            rules,
            now,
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
    let files = entries.values().filter(|entry| !entry.is_folder());
    u64::try_from(files.count()).unwrap_or(u64::MAX)
}

fn size(entry: &Entry) -> u64 {
    match entry {
        Entry::File { size, .. } => *size,
        Entry::Link { .. } | Entry::Folder { .. } => 0,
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
