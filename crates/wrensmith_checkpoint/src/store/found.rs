// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;
use std::time::SystemTime;

use wrensmith_project::Foreign;

use super::about::{About, OldPlace};
use super::{Checkpoints, Kept, StoreOf};

use crate::StoreError;
use crate::restore::Journal;

/// What came of [`Stores::open`](super::Stores::open).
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
    /// then [`Stores::choose`](super::Stores::choose).
    ///
    /// The question says why the app cannot know it: a copy of a folder, a new clone or a copy of a whole
    /// disk can look the same as the first project. It also says that no answer loses anything: when these
    /// can be the checkpoints of another folder, the project gets a copy and that folder keeps its own.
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
    /// Whether a restore stopped there. The project is then possibly a mix of two states, and the
    /// checkpoints that are in use now know nothing of it.
    pub has_stopped_restore: HasStopped,
}

/// Whether a store that nobody can read has a restore that stopped in the middle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HasStopped {
    /// It has one. Tell the user to finish it after the repair, before going on with the project.
    Yes,
    /// It has none.
    No,
    /// The note about it cannot be read either.
    Unknown,
}

impl Unread {
    pub(super) fn new(folder: PathBuf, error: StoreError) -> Self {
        let has_stopped_restore = match Journal::open(&folder) {
            Ok(Some(journal)) if journal.has_changes() => HasStopped::Yes,
            Ok(_) => HasStopped::No,
            Err(_) => HasStopped::Unknown,
        };
        Self {
            folder,
            error,
            has_stopped_restore,
        }
    }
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
    pub(super) folder: PathBuf,
    pub(super) number: Option<String>,
}

/// What the user says about a [`Candidate`].
#[derive(Clone, Copy, Debug)]
pub enum Choice<'a> {
    /// It is the same project, so it goes on with these checkpoints, or with a copy of them.
    Use(&'a Candidate),
    /// The user picked these checkpoints from [`Stores::list`](super::Stores::list), because the app does not
    /// know the project again. Any store can be chosen, also one that another project uses. Say before that
    /// this project gets a copy, and that the first store stays as it is until somebody deletes it.
    ByHand(&'a StoreOf),
    /// It is another project. It begins without a checkpoint, and the others stay as they are.
    StartNew,
}

impl Candidate {
    pub(super) fn new(
        folder: PathBuf,
        about: &About,
        old_place: OldPlace,
    ) -> Result<Self, StoreError> {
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
