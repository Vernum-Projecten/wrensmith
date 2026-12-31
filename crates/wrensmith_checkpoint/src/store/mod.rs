// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds the store of a project, and does the work with its checkpoints.
//!
//! - `all`: finds the store of a project between those of all projects
//! - `about`: which project a store belongs to, also after its folder moved
//! - `copy`: the checkpoints of one project for another one
//! - `found`: which stores fit a project
//! - `kept`: the file of one checkpoint
//! - `look`: whether the contents are still there and right
//! - `lock`: lets one session work at a time
//! - `clean`: which checkpoints go away
//! - `json`: small files

mod about;
mod all;
mod clean;
mod copy;
mod found;
mod json;
mod kept;
mod lock;
mod look;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::trust::{IgnoreRules, Marks, OwnFolders};
use wrensmith_project::{ProjectRoot, has_numbers_of_files};

use about::About;
pub use about::OldPlace;
pub use all::{InUse, Listed, StoreOf, Stores};
pub use clean::Rule;
pub use found::{Candidate, Choice, Found, HasStopped, Opened, Unread};
pub(crate) use json::{read as read_json, write as write_json};
pub(crate) use kept::Kept;
pub use kept::{Cause, Checkpoint, CheckpointId, NeededBy};
use kept::{NewKept, left_out_as_text, left_out_from_text};
use lock::Held;

use crate::contents::{Contents, Hash, clear_unfinished, entries};
use crate::listing::{self, Entry};
use crate::scan::{self, LeftOut, Place, Seen, Snapshot, Why};
use crate::{StoreError, Work};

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
    /// The number of the folder when it was opened, and whether no other folder can have it.
    number: Option<String>,
    is_sure: bool,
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

impl Checkpoints {
    fn new(
        root: &ProjectRoot,
        now: &About,
        own: &OwnFolders,
        all: PathBuf,
        store: PathBuf,
    ) -> Self {
        Self {
            root: root.clone(),
            all,
            store,
            own: own.clone(),
            number: now.number(),
            is_sure: now.is_sure,
        }
    }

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
        let mut seen = self.known_files();
        seen.forget(doubtful);
        let mut adding = open.contents.adding();
        let snapshot = scan::take(
            &self.place(&rules, Some(new.now)),
            also,
            &seen,
            Some(&mut adding),
            work,
        )?;
        // The scan notices a change while it runs, and this one before it.
        self.is_in_its_place()?;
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
        let seen = self.known_files();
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
        // One that cannot be read is found when somebody needs it.
        if let Ok(Some(about)) = About::open(&self.store)
            && !about.is_used_by(self.number.as_deref())
        {
            return Err(StoreError::Taken);
        }
        self.is_in_its_place()?;
        clear_unfinished(&self.store);
        Ok(Open {
            contents: Contents::open(&self.store)?,
            _held: held,
        })
    }

    /// Makes sure that no other folder took the place of the project since it was opened.
    ///
    /// Its files would otherwise get into these checkpoints, and a restore would change them. Where the disk
    /// says too little, nobody can know it.
    fn is_in_its_place(&self) -> Result<(), StoreError> {
        if self.is_sure && Marks::of(&self.root).folder != self.number {
            return Err(StoreError::ProjectMoved);
        }
        Ok(())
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

    /// Returns the folder of the stores of all projects.
    pub(crate) fn all(&self) -> &Path {
        &self.all
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.store
    }

    /// Returns the folder of the project that a store belongs to, when no other one took its place.
    ///
    /// Also says whether that is sure. A disk that says too little cannot tell which folder stands there.
    pub(crate) fn project_of(store: &Path) -> Option<(PathBuf, bool)> {
        let about = About::open(store).ok().flatten()?;
        let folder = about.folder()?;
        let marks = Marks::of(&ProjectRoot::open(&folder).ok()?);
        let is_possible = !marks.is_sure || about.is_number(marks.folder.as_deref());
        let folder = folder.canonicalize().ok()?;
        is_possible.then_some((folder, marks.is_sure))
    }

    /// Returns the files that nobody has to read again.
    ///
    /// Another disk can stand in the place of one whose mark is not sure, and without numbers of files two of
    /// the same size and time look the same. So there every one is read.
    fn known_files(&self) -> Seen {
        if Marks::of(&self.root).is_sure && has_numbers_of_files(self.root.folder()) {
            Seen::open(&self.seen())
        } else {
            Seen::default()
        }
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
