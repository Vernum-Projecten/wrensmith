// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The open scenes, in the app and outside of the engine.
//!
//! The engine runs code of the game and can end at any time. So the app holds the scenes with their
//! lists of undo, and the engine follows a copy of the one in front. Every change of a scene goes
//! through [`Desk::ask`], whether a person or an agent makes it.
//!
//! This crate uses neither GPUI nor Bevy.
//!
//! ```no_run
//! use wrensmith_desk::Desk;
//! use wrensmith_link::message::{LoadScene, OpenProject, PathInProject, Undo, UnsavedEdits};
//! # use wrensmith_project::{Folders, ProjectRoot};
//! use wrensmith_scene::file::Recovery;
//!
//! # fn run(folders: &Folders, project: &ProjectRoot) -> Result<(), Box<dyn std::error::Error>> {
//! let desk = Desk::open(Some(Recovery::folder(folders)))?;
//! let (folder, unsaved) = (project.into(), UnsavedEdits::Keep);
//! let scene = PathInProject::new(&project.resolve("assets/village.bsn")?)?;
//! desk.ask(OpenProject { folder, unsaved }).wait()?;
//! desk.ask(LoadScene { scene: scene.clone() }).wait()?;
//! desk.ask(Undo { scene }).wait()?;
//! # Ok(())
//! # }
//! ```

#![cfg_attr(
    test,
    expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )
)]

mod ask;
mod bell;
mod desk;
mod disk;
mod open;
mod questions;
mod read;
mod room;
#[cfg(test)]
mod tests;
mod trouble;
mod view;

pub use ask::{Ask, DeskError, Pending};
pub use desk::{Desk, News};
