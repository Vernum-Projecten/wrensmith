// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Gives the engine its version on Windows.

#[path = "../wrensmith/build/resource.rs"]
mod resource;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // In a game that version belongs to the game.
    if std::env::var_os("CARGO_FEATURE_OWN").is_some() {
        resource::put_in();
    }
}
