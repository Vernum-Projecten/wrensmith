// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine of Wrensmith: a Bevy process without a window.
//!
//! The app starts it, hands it an invitation on its standard input, and talks to it through
//! [`wrensmith_link`]. The engine opens the scenes of a project, draws them into pictures and
//! gives Bevy what the user does in the view. This is the only crate that uses Bevy.
//!
//! - `start` finds the graphics card, builds the Bevy app and says how it all ends.
//! - `pace` is the main loop. It decides when Bevy works and when it draws.
//! - `questions` answers what the app asks.
//! - `scene` holds the open scenes, and lets the view follow each edit of them.
//! - `disk` saves scenes, keeps unsaved edits for a crash, and notices changes from outside.
//! - `view` is the picture and the camera in it.
//! - `gaze` moves that camera, and `show` says how the view shows a scene.
//! - `select` knows what is selected, and `tools` what the mouse does.
//! - `small` makes small pictures of files, in an engine that the app starts for it. A game has none of it.
//! - `picture` copies what the graphics card drew and hands it to the app.
//! - `input` turns the mouse and the keys into the events of Bevy.
//!
//! # What a later part can count on
//!
//! - The view is the primary [`Window`](bevy::window::Window) of Bevy. It has no screen, but its
//!   size, its scale and the pointer in it are true. So ordinary systems for input work.
//! - The pointer of Bevy's picking is on the picture, where the camera of the view draws.
//! - Bevy draws only when something asks for it. Every change of any component does, on a thing
//!   that has a place in the world, and so does making or removing one. A changed picture, mesh,
//!   material, font or shader does too, and every key, button, wheel, size and question. A pointer
//!   that only moves does not.
//! - Of the resources, only the background and the light around everything do. Whoever changes
//!   another one, or draws something that no component shows, such as a gizmo, writes a
//!   [`RequestRedraw`](bevy::window::RequestRedraw), once for each picture.

#![expect(
    clippy::needless_pass_by_value,
    reason = "Bevy hands a system its parameters by value"
)]
#![cfg_attr(
    test,
    expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )
)]

#[cfg(test)]
mod desk;
mod gaze;
mod input;
mod pace;
mod picture;
mod questions;
mod scene;
mod select;
mod show;
#[cfg(feature = "own")]
mod small;
mod start;
mod tools;
mod values;
mod view;

pub use start::{BEVY, Ending, run};
