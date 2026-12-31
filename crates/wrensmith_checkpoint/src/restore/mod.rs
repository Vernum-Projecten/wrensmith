// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Brings an earlier state back.
//!
//! The present state is recorded first. Then every earlier file is written to a folder of ours in the
//! project, on the disk where it has to be. Only when all of them are there and checked, a note says
//! that the project changes, and from then on files only get another name. So a full disk, a damaged
//! checkpoint or a folder without rights shows before anything changes. A file that goes moves to our
//! folder first and is compared there. After a crash the note says how to go on or back.
//!
//! - `plan`: what has to happen
//! - `stage`: gets the files ready
//! - `change`: changes the project
//! - `give_back`: gives what a crash left in our folder a place again
//! - `journal`: the note
//! - `recover`: goes on without a damaged note

mod change;
mod give_back;
mod journal;
mod plan;
mod recover;
mod stage;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::Foreign;

pub(crate) use journal::Journal;
pub use plan::WhyKept;
pub use recover::{Recovered, Stays, WhyStays};

use change::{Change, Clock, Halt};
use give_back::Given;
use journal::{Found, Missing, search};
use plan::{Old, Plan};
use stage::Stage;

use crate::contents::Hash;
use crate::listing::Entry;
use crate::scan::Snapshot;
use crate::store::{Kept, Open, State};
use crate::work::{Step, in_threads};
use crate::{Cause, CheckpointId, Checkpoints, NewCheckpoint, RestoreError, StoreError, Work};

/// What a restore did.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Restored {
    /// The checkpoint with the state before it. Restoring that one undoes this.
    pub before: CheckpointId,
    /// The checkpoint with the state just before this call. It is a later one than `before` when an earlier
    /// try stopped, and has what somebody did since then.
    pub recorded: CheckpointId,
    /// Files and links that came back, or are as they were.
    pub written: Vec<Foreign<PathBuf>>,
    /// Files and links that are gone, because the checkpoint had none there. `before` has them.
    pub removed: Vec<Foreign<PathBuf>>,
    /// What stayed as it is now, and why. The project is not quite as it was there.
    pub kept: Vec<(Foreign<PathBuf>, WhyKept)>,
    /// Where disks belong that were connected when an earlier try stopped, and were not when this one
    /// looked for them. A text can lie there that somebody wrote in that moment.
    /// [`Checkpoints::fetch_from_disks`] gets it when the disk is there.
    pub not_connected: Vec<Foreign<PathBuf>>,
    /// Folders of ours that a try before this one made and that are nowhere in the project now. Somebody
    /// deleted them, or moved a folder with one out of the project. One in a folder that nobody may look into
    /// is here too. A text that a program wrote in the moment of the crash can be in there.
    /// [`Checkpoints::fetch_from_disks`] gets it when the folder is back, and
    /// [`Checkpoints::stop_waiting`] gives it up.
    pub not_found: Vec<Foreign<PathBuf>>,
    /// Texts that a program wrote to an open file while an earlier try stopped, also those that a try
    /// gave back before this one. Tell the user where they are, because nothing else shows it.
    pub given_back: Vec<GivenBack>,
}

/// A file that a crash left in a folder of ours, and that stands in the project again.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct GivenBack {
    /// The file that somebody wrote to.
    pub file: Foreign<PathBuf>,
    /// Where it stands now. That is another name when something else took its place.
    pub now: Foreign<PathBuf>,
    /// The first checkpoint that has it under that name. An ignored name is in none, and another checkpoint can
    /// have the same text elsewhere. With [`Way::Back`] it can stand only in the checkpoint, because the state
    /// before had no such file.
    pub checkpoint: Option<CheckpointId>,
    /// Whether it still stands there. An earlier try can have given it back, and somebody changed or deleted it
    /// since then. When no checkpoint has it either, say that it is gone.
    pub is_there: bool,
}

/// What to do when the store has lost something of a checkpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IfDamaged {
    Stop,
    LeaveOut,
}

/// A restore that stopped in the middle, for example when the computer went out.
///
/// A part of the project is from now and a part from then. Ask the user which way to go.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Unfinished {
    /// The folder of the project in which it began, when that is another one than now. The project moved
    /// since then, or it got the checkpoints of another project. Name it in the question, and say that both
    /// answers replace files in this project.
    pub began_in: Option<Foreign<PathBuf>>,
    /// The state before the restore, for [`Way::Back`].
    pub before: CheckpointId,
    /// The state that the user asked for, for [`Way::On`].
    pub to: CheckpointId,
}

/// Which way to finish a restore that stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Way {
    /// To the state that the user asked for.
    On,
    /// To the state before the restore.
    Back,
}

impl Checkpoints {
    /// Brings the project back to a checkpoint, after recording its present state.
    ///
    /// Files that are not recorded stay: ignored ones, secrets, and whatever changes while this runs.
    /// Git stays as it is too, so it shows the files that came back as changes.
    ///
    /// Only the user may ask for this.
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`]. With each of them but [`RestoreError::Halted`], the project is as it
    /// was.
    pub fn restore(
        &self,
        to: CheckpointId,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Restored, RestoreError> {
        self.restore_or(IfDamaged::Stop, to, now, work)
    }

    /// Brings back everything that the store still has of a checkpoint.
    ///
    /// Offer this after [`RestoreError::Damaged`]. The damaged files stay as they are now, and
    /// [`Restored::kept`] names them. Otherwise it is the same as [`Checkpoints::restore`].
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`], as [`Checkpoints::restore`] does.
    pub fn restore_without_damaged(
        &self,
        to: CheckpointId,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Restored, RestoreError> {
        self.restore_or(IfDamaged::LeaveOut, to, now, work)
    }

    fn restore_or(
        &self,
        damaged: IfDamaged,
        to: CheckpointId,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Restored, RestoreError> {
        // Waiting for another session takes time too.
        let clock = Clock::starting(now);
        let mut open = self.hold(work)?;
        if self.stopped()?.is_some() {
            return Err(RestoreError::Unfinished);
        }
        self.restore_in(&mut open, to, None, damaged, clock, work)
    }

    /// Looks for a restore that stopped in the middle. Ask when a project opens, before anything reads
    /// it.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the note about it cannot be read.
    pub fn unfinished(&self, work: &Work<'_>) -> Result<Option<Unfinished>, StoreError> {
        // Without the lock, a restore that another session makes right now would look like one.
        let _open = self.hold(work)?;
        Ok(self.stopped()?.map(|journal| Unfinished {
            began_in: journal.began_in(self.root().folder()).map(Foreign::from),
            before: journal.before,
            to: journal.to,
        }))
    }

    /// Finishes a restore that stopped, in the way that the user chose.
    ///
    /// The mixed state is recorded first, so nothing gets lost that somebody wrote since then. Without
    /// an unfinished restore nothing happens, and nothing comes back.
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`]. The restore stays unfinished then.
    pub fn finish(
        &self,
        way: Way,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Option<Restored>, RestoreError> {
        self.finish_or(IfDamaged::Stop, way, now, work)
    }

    /// Finishes a restore that stopped, with everything that the store still has.
    ///
    /// Offer this after [`RestoreError::Damaged`], as with [`Checkpoints::restore_without_damaged`]. After
    /// [`StoreError::NoList`] nothing can come back that way. Offer the other way first. This one then ends
    /// the restore and leaves the project as it is now.
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`]. The restore stays unfinished then.
    pub fn finish_without_damaged(
        &self,
        way: Way,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Option<Restored>, RestoreError> {
        self.finish_or(IfDamaged::LeaveOut, way, now, work)
    }

    fn finish_or(
        &self,
        damaged: IfDamaged,
        way: Way,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Option<Restored>, RestoreError> {
        let clock = Clock::starting(now);
        let mut open = self.hold(work)?;
        let Some(journal) = self.stopped()? else {
            return Ok(None);
        };
        let to = match way {
            Way::On => journal.to,
            Way::Back => journal.before,
        };
        self.restore_in(&mut open, to, Some(journal), damaged, clock, work)
            .map(Some)
    }

    /// Gets files of the user from a disk that was not connected when a restore was finished.
    ///
    /// Ask when a project opens, and when a disk comes back. Without such a disk nothing happens. A folder
    /// that got another name in the meantime is found too. What no
    /// checkpoint has comes back into the project, under a free name when its own is taken.
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`] when a file cannot get a place. It waits until the next time then.
    pub fn fetch_from_disks(&self, work: &Work<'_>) -> Result<Vec<GivenBack>, RestoreError> {
        let root = self.root().folder();
        let lost = {
            let _open = self.hold(work)?;
            let waiting = Journal::waiting(self.folder())?;
            if waiting.is_empty() {
                return Ok(Vec::new());
            }
            waiting
                .iter()
                .flat_map(|journal| journal.lost(root))
                .collect()
        };
        // It can take long in a large project, and other sessions go on in the meantime.
        let places = search(root, &lost, work)?;
        let open = self.hold(work)?;
        let mut waiting = Journal::waiting(self.folder())?;
        let mut back = Vec::new();
        for place in 0..waiting.len() {
            let Some(journal) = waiting.get_mut(place) else {
                break;
            };
            journal.take_moved(root, &places);
            // A checkpoint has the rest, and nobody writes to a file whose disk was away.
            let given = self.give_back(&open, journal, &|_| Ok(()), work);
            self.name_checkpoints(&open, journal);
            back.extend(journal.given(root));
            if let Err(error) = given {
                // The next time tells what this one gave back.
                Journal::keep_waiting(&waiting, self.folder())?;
                return Err(error);
            }
        }
        Journal::wait_on(waiting, self.folder(), root)?;
        Ok(back)
    }

    /// Lists the folders of ours that [`Checkpoints::fetch_from_disks`] still looks for, at the place where
    /// they were last. The two checkpoints of their restore stay as long.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the note about them cannot be read.
    pub fn waits_for(&self, work: &Work<'_>) -> Result<Vec<Foreign<PathBuf>>, StoreError> {
        let _open = self.hold(work)?;
        let waiting = Journal::waiting(self.folder())?;
        let folders = waiting.iter().flat_map(Journal::waits_for);
        Ok(folders.map(Foreign::from).collect())
    }

    /// Gives up these folders of [`Checkpoints::waits_for`], because they do not come back.
    ///
    /// Only the user may ask for this, and only for the folders that they saw. The question has to say that
    /// a text can be in there that somebody wrote just before the crash, and that nothing looks for it any
    /// more. Nothing in the project or on a disk changes. One that is not in `folders` goes on waiting.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the note about them cannot be removed.
    pub fn stop_waiting(
        &self,
        folders: &[Foreign<PathBuf>],
        work: &Work<'_>,
    ) -> Result<(), StoreError> {
        let _open = self.hold(work)?;
        let given_up = folders
            .iter()
            .map(|folder| folder.raw().as_path())
            .collect();
        Journal::stop_waiting(self.folder(), &given_up)
    }

    /// Returns the note of a restore that changed something. One that did not is cleaned up here.
    fn stopped(&self) -> Result<Option<Journal>, StoreError> {
        let Some(mut journal) = Journal::open(self.folder())? else {
            return Ok(None);
        };
        if journal.changes {
            return Ok(Some(journal));
        }
        journal.clean_up(self.folder(), self.root().folder())?;
        Ok(None)
    }

    fn restore_in(
        &self,
        open: &mut Open,
        to: CheckpointId,
        mut earlier: Option<Journal>,
        if_damaged: IfDamaged,
        clock: Clock,
        work: &Work<'_>,
    ) -> Result<Restored, RestoreError> {
        let root = self.root().folder();
        let keep = |journal: &Journal| journal.save(self.folder());
        let rest = match &mut earlier {
            Some(journal) => {
                let places = search(root, &journal.lost(root), work)?;
                journal.take_moved(root, &places);
                self.give_back(open, journal, &keep, work)?
            }
            None => Vec::new(),
        };
        let wanted = Kept::open(self.folder(), to).and_then(|kept| self.state(open, &kept));
        let wanted = match wanted {
            // Otherwise nobody could end a restore whose two checkpoints are both damaged.
            Err(StoreError::NoList(_) | StoreError::Damaged(_))
                if earlier.is_some() && if_damaged == IfDamaged::LeaveOut =>
            {
                State::unknown(to)
            }
            wanted => wanted?,
        };
        let mut also: BTreeSet<PathBuf> = wanted.entries.keys().cloned().collect();
        also.extend(earlier.iter().flat_map(Journal::places));
        let (present_id, present, mut plan) =
            self.record_whole(open, &wanted, &also, clock, work)?;
        // Both ways of an earlier restore stay as they are, however often it stops.
        let mut journal = earlier.unwrap_or_else(|| Journal::new(root, present_id, to));
        if journal.has_given(present_id, &present.entries) {
            journal.save(self.folder())?;
        }
        if plan.is_empty() && (wanted.damaged.is_empty() || if_damaged == IfDamaged::LeaveOut) {
            leave_damaged(&mut plan, wanted.damaged);
            let kept = self.last_look(&journal, &rest)?;
            let missing = journal.close(self.folder(), root)?;
            self.name_checkpoints(open, &mut journal);
            return Ok(restored(root, &journal, &plan, &kept, missing, present_id));
        }
        let held = change::in_use(root, &plan);
        if !held.is_empty() {
            return Err(RestoreError::InUse(
                held.into_iter().map(Foreign::from).collect(),
            ));
        }
        let mut stage = Stage::new(root, &plan)?;
        journal.begin(root, to, stage.folders(), &stage.places());
        journal.save(self.folder())?;
        let filled = stage.fill(&mut plan, &open.contents, work);
        let filled = filled.and_then(|mut damaged| {
            work.check()?;
            damaged.extend(wanted.damaged);
            if if_damaged == IfDamaged::Stop && !damaged.is_empty() {
                let damaged = damaged.into_iter().map(Foreign::from).collect();
                return Err(RestoreError::Damaged(damaged));
            }
            leave_damaged(&mut plan, damaged);
            Ok(())
        });
        if let Err(error) = filled {
            if journal.changes {
                // The note forgets these folders first, because it would look for them.
                journal.forget_last();
                journal.save(self.folder())?;
                drop(stage);
            } else {
                drop(stage);
                journal.clean_up(self.folder(), root)?;
            }
            return Err(error);
        }
        journal.changes = true;
        journal.save(self.folder())?;
        // From here on the folders belong to the note.
        stage.keep();
        let before = journal.before;
        let halted = |halt: Halt| RestoreError::Halted {
            before,
            path: halt.path.into(),
            source: halt.source,
        };
        let mut change = Change::new(root, &plan, &stage, clock);
        change.run(work).map_err(halted)?;
        // One of ours can lie in a folder that is closed afterwards.
        let last = self.last_look(&journal, &rest)?;
        let mut kept = change.end().map_err(halted)?;
        kept.extend(last);
        let missing = journal.close(self.folder(), root)?;
        self.name_checkpoints(open, &mut journal);
        Ok(restored(root, &journal, &plan, &kept, missing, present_id))
    }

    /// Finds the checkpoint that really has each text that stands again, for the answer.
    ///
    /// The restore is over by then, so nothing here stops it. A checkpoint that cannot be read is not named.
    fn name_checkpoints(&self, open: &Open, journal: &mut Journal) {
        if !journal.gave_back() {
            return;
        }
        let ids = Kept::all(self.folder()).unwrap_or_default().into_iter();
        let before = journal.before;
        let later = ids.filter(|id| *id > before).filter_map(|id| {
            let state = Kept::open(self.folder(), id).and_then(|kept| self.state(open, &kept));
            Some((id, state.ok()?.entries))
        });
        let to_the_end = Work::new(&|_| {}, &|| true);
        journal.ask_again(later, |hash| {
            open.contents.is_whole(hash, &to_the_end).unwrap_or(false)
        });
    }

    /// Records the present state, and makes sure that the store really has everything that goes.
    ///
    /// The store can be damaged, and the system can say that a file did not change although it did. Then
    /// the project has the only good copy, and it is recorded again.
    fn record_whole(
        &self,
        open: &mut Open,
        wanted: &State,
        also: &BTreeSet<PathBuf>,
        clock: Clock,
        work: &Work<'_>,
    ) -> Result<(CheckpointId, Snapshot, Plan), RestoreError> {
        let mut doubtful = BTreeSet::new();
        let also: BTreeSet<&Path> = also.iter().map(PathBuf::as_path).collect();
        let mut tries = 0;
        loop {
            let new = NewCheckpoint {
                now: clock.now(),
                cause: Cause::Restore(wanted.id),
                label: None,
                needed_by: None,
            };
            let (kept, present) = self.record_in(open, new, &also, &doubtful, work)?;
            let id = kept.shown().id;
            let plan = Plan::new(self.root().folder(), &present, wanted);
            let doubts = self.doubts(open, &plan, work)?;
            tries += 1;
            if doubts.broken.is_empty() && (doubts.changed.is_empty() || tries == TRIES) {
                // One that changes all the time stays, because it is compared again when it goes.
                return Ok((id, present, plan));
            }
            Kept::remove(self.folder(), id)?;
            if tries == TRIES {
                let place = doubts.broken.first().map(|hash| open.contents.place(*hash));
                return Err(StoreError::Damaged(place.unwrap_or_default()).into());
            }
            for hash in doubts.broken {
                open.contents.distrust(hash);
            }
            doubtful.extend(doubts.changed);
        }
    }

    /// Compares everything that goes with what the store has of it.
    fn doubts(&self, open: &Open, plan: &Plan, work: &Work<'_>) -> Result<Doubts, StoreError> {
        let mut doubts = Doubts::default();
        let root = self.root().folder();
        let files = plan.goes().filter_map(|(path, old)| match old.entry {
            Entry::File { hash, .. } => Some((path, old, hash)),
            Entry::Link { .. } | Entry::Folder { .. } => None,
        });
        let files: Vec<(&PathBuf, &Old, Hash)> = files.collect();
        let total = u64::try_from(files.len()).ok();
        let mut done = 0_u64;
        let compare = |(path, old, hash): (&PathBuf, &Old, Hash)| {
            // A file that is gone or closed by now is looked at again when it goes.
            let is_same = change::is_recorded(&root.join(path), &old.entry).unwrap_or(true);
            let is_whole = open.contents.is_whole(hash, work);
            (path.clone(), hash, is_same, is_whole)
        };
        in_threads(
            files.into_iter(),
            work,
            compare,
            |(path, hash, is_same, is_whole)| {
                done = done.saturating_add(1);
                work.tell(Step::Checking, done, total);
                if !is_whole? {
                    doubts.broken.insert(hash);
                }
                if !is_same {
                    doubts.changed.insert(path);
                }
                Ok::<(), StoreError>(())
            },
        )?;
        work.check()?;
        Ok(doubts)
    }

    /// Gives files of the user a place again that a crash left in one of our folders.
    ///
    /// That happens when somebody wrote to a file in the moment in which it went, or still had it open.
    /// What a checkpoint has comes back, for another look at the end. Our own files go, because the
    /// next try writes them again. The note says what stands where, and `keep` writes it down each time.
    fn give_back(
        &self,
        open: &Open,
        journal: &mut Journal,
        keep: &dyn Fn(&Journal) -> Result<(), StoreError>,
        work: &Work<'_>,
    ) -> Result<Vec<Rest>, RestoreError> {
        let root = self.root().folder();
        let mut states = BTreeMap::new();
        for id in [journal.before, journal.to] {
            // NOTE: our own design; one that cannot be read makes us keep more, and never less.
            let kept = Kept::open(self.folder(), id);
            if let Ok(state) = kept.and_then(|kept| self.state(open, &kept)) {
                states.insert(id, state);
            }
        }
        let mut rest = Vec::new();
        for found in journal.left_behind(root) {
            work.check()?;
            let entry = |id| {
                states
                    .get(&id)
                    .and_then(|state| state.entries.get(&found.path))
            };
            let is = |entry: &Entry| {
                let is_whole = match entry {
                    Entry::File { hash, .. } => open.contents.is_whole(*hash, work)?,
                    Entry::Link { .. } | Entry::Folder { .. } => true,
                };
                // One that cannot be read is no reason to delete it.
                Ok::<bool, StoreError>(
                    is_whole && change::is_recorded(&found.at, entry).unwrap_or(false),
                )
            };
            let mut same = None;
            // The files that somebody wrote were there before, and what we put ready goes there.
            let other = if found.to == journal.to {
                journal.before
            } else {
                journal.to
            };
            for id in [other, found.to] {
                if let Some(entry) = entry(id)
                    && is(entry)?
                {
                    same = Some((id, entry.clone()));
                    break;
                }
            }
            match same {
                Some((id, _)) if id == found.to => {
                    // NOTE: our own design; one that stays takes room until the end.
                    drop(std::fs::remove_file(&found.at));
                }
                Some((_, entry)) => rest.push(Rest { found, entry }),
                None => {
                    let given = give_back(root, journal, &found)?;
                    for now in given.beside.iter().chain([&given.path]) {
                        journal.give(root, &found.path, now);
                    }
                    keep(journal)?;
                    rest.extend(given.copied.map(|entry| Rest { found, entry }));
                }
            }
        }
        Ok(rest)
    }

    /// Looks once more at what an earlier try took away, just before it goes for good.
    fn last_look(
        &self,
        journal: &Journal,
        rest: &[Rest],
    ) -> Result<BTreeMap<PathBuf, WhyKept>, RestoreError> {
        let mut kept = BTreeMap::new();
        for Rest { found, entry } in rest {
            if !change::is_recorded(&found.at, entry).unwrap_or(false) {
                let given = give_back(self.root().folder(), journal, found)?;
                let given = given.beside.into_iter().chain([given.path]);
                kept.extend(given.map(|path| (path, WhyKept::ChangedMeanwhile)));
            }
        }
        Ok(kept)
    }
}

/// Leaves everything that the store has lost as it is now.
fn leave_damaged(plan: &mut Plan, damaged: BTreeSet<PathBuf>) {
    // Without the list of what was left out, everything that is new stays, and the plan names it.
    for path in damaged
        .into_iter()
        .filter(|path| !path.as_os_str().is_empty())
    {
        plan.leave(path, WhyKept::Damaged);
    }
}

fn give_back(root: &Path, journal: &Journal, found: &Found) -> Result<Given, RestoreError> {
    give_back::give_back(root, &found.at, &found.path).map_err(|source| RestoreError::Halted {
        before: journal.before,
        path: found.path.clone().into(),
        source,
    })
}

/// Something that an earlier try took away, and that a checkpoint has.
#[derive(Debug)]
struct Rest {
    found: Found,
    entry: Entry,
}

/// So often the present state is recorded when the store or the system said something wrong.
const TRIES: u32 = 3;

/// What does not fit when the project is compared with the checkpoint that was just made.
#[derive(Debug, Default)]
struct Doubts {
    /// Contents that are damaged in the store.
    broken: BTreeSet<Hash>,
    /// Files that hold something else than the checkpoint says.
    changed: BTreeSet<PathBuf>,
}

/// Puts together what happened, without what stayed.
fn restored(
    root: &Path,
    journal: &Journal,
    plan: &Plan,
    stayed: &BTreeMap<PathBuf, WhyKept>,
    missing: Missing,
    recorded: CheckpointId,
) -> Restored {
    let written = plan.put.keys().filter(|path| !stayed.contains_key(*path));
    let removed = plan.remove.keys();
    let removed =
        removed.filter(|path| !stayed.contains_key(*path) && !plan.put.contains_key(*path));
    let known = plan.kept.iter().map(|(path, why)| (path, *why));
    let known = known.chain(stayed.iter().map(|(path, why)| (path, *why)));
    let mut all: Vec<(Foreign<PathBuf>, WhyKept)> = known
        .map(|(path, why)| (path.clone().into(), why))
        .collect();
    all.sort_by(|(one, _), (other, _)| one.raw().cmp(other.raw()));
    Restored {
        before: journal.before,
        recorded,
        written: written.map(|path| path.clone().into()).collect(),
        removed: removed.map(|path| path.clone().into()).collect(),
        kept: all,
        not_connected: missing.disks.into_iter().map(Foreign::from).collect(),
        not_found: missing.folders.into_iter().map(Foreign::from).collect(),
        given_back: journal.given(root),
    }
}
