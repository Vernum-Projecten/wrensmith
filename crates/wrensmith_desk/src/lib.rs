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
//! # How the app uses it
//!
//! 1. A window opens one [`Desk`], with the folder for unsaved edits.
//! 2. [`Desk::open_project`] gives a [`Project`] and its [`ProjectNews`]. Every question goes through the project, and
//!    each agent gets its own one from [`Project::for_agent`]. A clone is the same person. The window has the news alone. After another project opened, the old one answers
//!    [`DeskError::OtherProject`].
//! 3. The app asks the engine to open the same project, waits for the answer, and gives it to
//!    [`Project::draw_with`]. When the engine is gone, the app gives `None`, and later the next engine. The scenes
//!    and their lists of undo are the same all the time. [`Project::game_reads_lists`] says what the library of the
//!    game can read.
//! 4. [`LoadScene`](wrensmith_link::message::LoadScene) opens a scene and puts it in front. Its answer comes from the
//!    file, also without an engine. [`News::InView`] says that the picture shows it, and [`News::NotInView`] that the
//!    engine does not take it.
//! 5. Before the app closes something, it takes [`Project::person_decides`], and keeps that until the person decided and
//!    the desk answered. Every window that asks takes its own one. Without it a save of an agent that waits still writes
//!    the file while the person looks at the question.
//!    [`Project::unsaved`] names the scenes that have unsaved edits, and so does closing with [`Unsaved::Keep`]. The app
//!    asks the person, and hands the same ones back with [`Unsaved::ThrowAway`].
//! 6. The app passes a press in the view on to the engine, and tells the desk with [`Project::drag_begins`], and
//!    after the release with [`Project::let_go`]. The desk makes the edit. [`News::Dragged`] says that the inspector can
//!    show newer places, which are in [`ProjectNews::dragged`].
//! 7. [`Desk::close`] writes down what is not saved, before the app ends. The app waits for its [`Closing`], which
//!    says what could not be written, and can ask the person when it takes long.
//!
//! # Example
//!
//! ```no_run
//! use wrensmith_desk::{Desk, Unsaved};
//! use wrensmith_link::message::{LoadScene, PathInProject, ProjectFolder, Undo};
//! # use wrensmith_project::Folders;
//! use wrensmith_scene::file::Recovery;
//!
//! // The folder comes with its mark, so another one that takes its place is refused.
//! # fn run(folders: &Folders, folder: ProjectFolder) -> Result<(), Box<dyn std::error::Error>> {
//! let desk = Desk::open(Some(Recovery::folder(folders)))?;
//! let scene = PathInProject::try_from("assets/village.bsn".to_owned())?;
//! let (project, _news) = desk.open_project(folder, Unsaved::Keep).wait()?;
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
mod closing;
mod copy;
mod desk;
mod disk;
mod drag;
mod kept;
mod open;
mod project;
mod questions;
mod read;
mod room;
#[cfg(test)]
mod tests;
mod view;

pub use ask::{Ask, DeskError, Pending};
pub use closing::{Closing, NotWritten};
pub use copy::SceneCopy;
pub use desk::{Desk, News};
pub use drag::DragView;
pub use kept::{Kept, kept_scenes};
pub use project::{
    Opening, PersonDecides, Project, ProjectNews, ReadsLists, SceneUses, Unsaved, UnsavedScene,
};
