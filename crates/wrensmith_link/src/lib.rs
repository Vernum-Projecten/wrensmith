// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Messages and pictures between the Wrensmith app and its engine, which are two processes.
//!
//! The app side is [`app`], the engine side is [`engine`], and [`message`] is what they say.
//! This crate starts and ends no process, and uses neither GPUI nor Bevy.
//!
//! The app opens a door, starts the engine, and waits for it:
//!
//! ```no_run
//! use std::io::Write;
//! use std::time::Duration;
//! use wrensmith_link::app::{Door, Expected, News, Pulse};
//! use wrensmith_link::message::{
//!     Input, OpenProject, PixelSize, ProjectFolder, ShowScene, ViewSize,
//! };
//! # use wrensmith_link::message::PathInProject;
//! # use wrensmith_project::{Folders, ProjectRoot};
//!
//! # fn run(
//! #     folders: &Folders,
//! #     project: &ProjectRoot,
//! #     trusted: &wrensmith_project::trust::TrustedProject,
//! #     game: wrensmith_project::ProjectPath,
//! #     piece: Vec<u8>,
//! #     start_engine: impl Fn() -> std::io::Result<Box<dyn Write>>,
//! # ) -> Result<(), Box<dyn std::error::Error>> {
//! let door = Door::open(folders)?;
//! // The standard input of the new process.
//! let input = start_engine()?;
//! door.invitation().give(input)?;
//! let expected = Expected { app: "0.1.0".parse()?, bevy: "0.20.1".parse()?, pulse: Pulse::default() };
//! let engine = door.wait(&expected, Duration::from_secs(30))?;
//!
//! let size = PixelSize::new(1280, 800).and_then(|pixels| ViewSize::new(pixels, 2.0));
//! if let Some(size) = size {
//!     engine.input(Input::View { size });
//! }
//! let limit = Duration::from_secs(60);
//! let mark = trusted.mark_of(&game)?;
//! let folder = ProjectFolder::new(game.absolute(), mark)?;
//! let opened = engine.ask(OpenProject { folder }, limit);
//! let scene = PathInProject::new(&project.resolve("assets/village.bsn")?)?;
//! // The desk of the app hands out the scene in pieces. This is the only one of it.
//! let piece = ShowScene { scene, version: 1, at: 0, more: 0, piece: piece.into() };
//! let loaded = engine.ask(piece, limit);
//! opened.wait()?;
//! loaded.wait()?;
//! if let Some(picture) = engine.picture() {
//!     println!("{:?} shows input {}", picture.size(), picture.input());
//! }
//! while let Some(news) = engine.news() {
//!     if let News::Gone { how, state } = news {
//!         println!("{how:?}, and it may be {:?}", state.suspects().next());
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! The engine takes the invitation, joins, and looks for messages in its main loop:
//!
//! ```no_run
//! use std::time::Duration;
//! use wrensmith_link::Invitation;
//! use wrensmith_link::engine::{Abilities, Drawing, FromApp, Introduction, Link, PixelFormat};
//! use wrensmith_link::message::{Asked, Done, InputNumber, PixelSize, Refusal};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let invitation = Invitation::get(std::io::stdin().lock())?;
//! let introduction = Introduction {
//!     engine: "0.1.0".parse()?,
//!     bevy: "0.20.1".parse()?,
//!     abilities: Abilities::all(),
//! };
//! let link = Link::join(invitation, introduction, Duration::from_secs(10))?;
//! let mut shown = InputNumber::default();
//! loop {
//!     while let Some(message) = link.next() {
//!         match message {
//!             FromApp::Asked(Asked::End(_, reply)) => {
//!                 reply.give(Done::new());
//!                 return Ok(());
//!             }
//!             FromApp::Asked(Asked::ShowScene(_, reply)) => reply.refuse(Refusal::NoProject),
//!             FromApp::Asked(_) => {} // Without an answer, the app hears that there is none.
//!             FromApp::Input { number, input: _ } => shown = number,
//!             FromApp::Gone(_) => return Ok(()),
//!             _ => {}
//!         }
//!     }
//!     let Some(size) = PixelSize::new(2, 2) else { return Ok(()) };
//!     link.show(Drawing::new(size, PixelFormat::Bgra8Srgb, 8, vec![255; 16], shown)?);
//! }
//! # }
//! ```

#![cfg_attr(
    test,
    expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )
)]

mod alarm;
pub mod app;
mod awake;
pub mod channel;
pub mod engine;
mod handshake;
#[cfg(test)]
mod in_time;
pub mod message;
mod picture;
mod queue;
mod trouble;
mod wire;

pub use handshake::{Invitation, InvitationError, OLDEST_PROTOCOL, PROTOCOL};
pub use trouble::Trouble;
pub use wire::{DEEPEST_MESSAGE, LARGEST_MESSAGE, Rubbish};
