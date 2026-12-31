// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Records the files of a project and brings them back.
//!
//! A checkpoint is the state of a project at one moment. It lies in the data folder of the app, so the
//! project, its Git repository and its history never change by it. No program starts, neither Git nor
//! anything that a project names, so this also works in a project that nobody trusts yet, in one
//! without Git, and in a repository that belongs to somebody else.
//!
//! - [`Stores`] finds the checkpoints of a project
//! - [`Checkpoints`] records, lists, compares, restores and cleans up
//! - [`LeftOut`] says what a checkpoint does not have. A restore never touches that
//!
//! ```
//! use std::time::SystemTime;
//! use wrensmith_checkpoint::{Cause, Found, NewCheckpoint, Stores, Work};
//! # use wrensmith_project::{Build, Folders, ProjectRoot, trust::OwnFolders};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # let around = tempfile::tempdir()?;
//! # let game = around.path().join("game");
//! # std::fs::create_dir_all(&game)?;
//! # let folders = Folders::inside(&around.path().join("app"), Build::Release);
//! let work = Work::new(&|_progress| {}, &|| true);
//! let own = OwnFolders::of(&folders, None);
//! let opened = Stores::new(&folders).open(&ProjectRoot::open(&game)?, &own, &work)?;
//! let Found::Ready(checkpoints) = opened.found else {
//!     return Err("there are checkpoints that possibly belong to this project, so ask the user".into());
//! };
//! std::fs::write(game.join("scene.ron"), "a tree")?;
//! let new = NewCheckpoint {
//!     now: SystemTime::now(),
//!     cause: Cause::Asked,
//!     label: Some("before the storm".into()),
//!     needed_by: None,
//! };
//! let checkpoint = checkpoints.record(new, &work)?.checkpoint;
//! std::fs::write(game.join("scene.ron"), "no tree")?;
//! let restored = checkpoints.restore(checkpoint.id, SystemTime::now(), &work)?;
//! assert_eq!(std::fs::read(game.join("scene.ron"))?, b"a tree");
//! // The state before that is there too.
//! checkpoints.restore(restored.before, SystemTime::now(), &work)?;
//! assert_eq!(std::fs::read(game.join("scene.ron"))?, b"no tree");
//! # Ok(())
//! # }
//! ```

mod compare;
mod contents;
mod error;
mod listing;
mod restore;
mod rights;
mod scan;
mod store;
mod work;
mod written;

pub use compare::Changes;
pub use error::{RestoreError, StoreError};
pub use restore::{GivenBack, Recovered, Restored, Stays, Unfinished, Way, WhyKept, WhyStays};
pub use scan::{LeftOut, Why};
pub use store::{
    Candidate, Cause, Checkpoint, CheckpointId, Checkpoints, Choice, Found, HasStopped, InUse,
    Listed, NeededBy, NewCheckpoint, OldPlace, Opened, Recorded, Rule, StoreOf, Stores, Unread,
};
pub use work::{Progress, Step, Work};
