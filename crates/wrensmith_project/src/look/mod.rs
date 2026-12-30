// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks at a folder that somebody wants to open, without running anything of it.
//!
//! Cargo, `rustc`, `rust-analyzer` and Git can all start programs that a project names, and so
//! can `cargo metadata`. So this reads `Cargo.toml` and `Cargo.lock` itself. The parser is the
//! one that Cargo uses, and what this code does not know it leaves alone.
//!
//! - `budget`: the end of a look at a project that is too large
//! - `read`: reads one file, never outside the folder and never too much
//! - `manifest`: what a `Cargo.toml` says
//! - `members`: the packages of a workspace and the local packages that they use
//! - `version`: which Bevy a game gets, and whether it fits
//! - `found`: puts it together

mod budget;
mod found;
mod manifest;
mod members;
pub(crate) mod read;
mod version;

pub use found::{Found, Game, LocalCode, Look, NoGame, RunsCode};
pub use read::{FileProblem, FileProblemKind};
pub use version::{BevyInUse, BevySource, BevyVersion, Extent, Support};

use std::path::Path;
use std::time::Duration;

use budget::Budget;

use crate::path::{PathError, ProjectRoot};

/// How long [`look_at`] looks. A project of a thousand packages needs less than a second.
const TIME: Duration = Duration::from_secs(10);

/// Looks at a folder. Nothing of it runs, and nothing in it changes.
///
/// It reads files, so call it in a background task. After ten seconds it stops, and says with
/// [`Look::incomplete`] that there was too much to look at.
///
/// # Errors
///
/// Returns an error when the folder itself is missing, cannot be read or is a file. Everything
/// that is wrong inside it stands in the [`Look`].
pub fn look_at(folder: &Path) -> Result<Look, PathError> {
    let root = ProjectRoot::open(folder)?;
    Ok(found::look(root, &Budget::new(TIME, &|| true)))
}

/// Looks at a folder like [`look_at`], for at most this time and only as long as `goes_on` says so.
///
/// It asks `goes_on` before each file and folder, so that has to answer at once. Nothing comes back
/// when it said no.
///
/// # Errors
///
/// Returns the same errors as [`look_at`].
pub fn look_while(
    folder: &Path,
    time: Duration,
    goes_on: &dyn Fn() -> bool,
) -> Result<Option<Look>, PathError> {
    let budget = Budget::new(time, goes_on);
    let look = found::look(ProjectRoot::open(folder)?, &budget);
    Ok((!budget.is_stopped()).then_some(look))
}
