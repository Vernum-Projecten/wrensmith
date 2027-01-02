// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A yard where a guard walks beside a crate.

mod looks;
mod play;

use bevy::prelude::*;
use wrensmith_loader::BsnPlugin;

use looks::LooksPlugin;
use play::PlayPlugin;

/// Starts the game, or shows it in Wrensmith.
pub fn main() {
    #[cfg(feature = "wrensmith")]
    wrensmith_game::view(LooksPlugin);

    App::new()
        .add_plugins((DefaultPlugins, BsnPlugin, LooksPlugin, PlayPlugin))
        .run();
}
