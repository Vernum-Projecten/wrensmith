// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The open scenes, in the app and outside of the engine.
//!
//! The engine runs code of the game and can end at any time. So the app holds the scenes with their
//! lists of undo, and the engine follows a copy of the one in front. Every change of a scene goes
//! through [`Project::ask`], whether a person or an agent makes it.
//!
//! This crate uses neither GPUI nor Bevy.
//!
//! ```no_run
//! use wrensmith_desk::{Desk, Unsaved};
//! use wrensmith_link::message::{LoadScene, PathInProject, Undo};
//! # use wrensmith_project::{Folders, ProjectRoot};
//! use wrensmith_scene::file::Recovery;
//!
//! # fn run(folders: &Folders, project: &ProjectRoot) -> Result<(), Box<dyn std::error::Error>> {
//! let desk = Desk::open(Some(Recovery::folder(folders)))?;
//! let scene = PathInProject::new(&project.resolve("assets/village.bsn")?)?;
//! let project = desk.open_project(project.into(), Unsaved::Keep).wait()?;
//! project.ask(LoadScene { scene: scene.clone() }).wait()?;
//! project.ask(Undo { scene }).wait()?;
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
mod project;
mod questions;
mod read;
mod room;
#[cfg(test)]
mod tests;
mod trouble;
mod view;

pub use ask::{Ask, DeskError, Pending};
pub use desk::{Desk, News};
pub use project::{Opening, Project, Unsaved, UnsavedScene};
