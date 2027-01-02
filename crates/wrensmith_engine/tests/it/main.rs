// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The real engine in a process of its own, with a graphics card or a driver that draws without
//! one.

#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::print_stdout,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod adding;
mod app_side;
mod colour_file;
mod desk;
mod drag_speed;
mod edits;
mod ending;
mod game;
mod hostile;
mod joining;
mod large;
mod limits;
mod looks;
mod measure;
mod net;
mod pictures;
mod project;
mod scenes;
mod second_try;
mod settings;
mod small;
mod small_camera;
mod sprites;
mod templates;
mod through;
mod tools;

/// The engine that Cargo built for these tests.
const ENGINE: &str = env!("CARGO_BIN_EXE_wrensmith_engine");
