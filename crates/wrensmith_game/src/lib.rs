// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Shows the scenes of your game in [Wrensmith](https://wrensmith.eu), with your own components in them.
//!
//! Your game has this library only while you make it, behind a feature that is never a default one:
//!
//! ```toml
//! [dependencies]
//! wrensmith_game = { version = "0.2", optional = true }
//!
//! [features]
//! wrensmith = ["dep:wrensmith_game"]
//! ```
//!
//! The call is the first line of the game, and names the plugins that draw:
//!
//! ```no_run
//! use bevy::app::{App, Plugin};
//!
//! /// What you see of your game, also while nobody plays.
//! struct LooksPlugin;
//!
//! impl Plugin for LooksPlugin {
//!     fn build(&self, app: &mut App) {
//!         // The systems that draw your components.
//!     }
//! }
//!
//! fn main() {
//!     // In a game, `#[cfg(feature = "wrensmith")]` stands above this line.
//!     wrensmith_game::view(LooksPlugin);
//!
//!     App::new().add_plugins(LooksPlugin).run();
//! }
//! ```
//!
//! - Every component with `#[derive(Reflect)]` and `#[reflect(Component)]` shows in Wrensmith, without a plugin.
//! - Time stands still in the view. Nothing falls and nobody walks, until you play.
//! - Name the plugins of an add-on whose components stand in your scenes. A component can need what its plugin brings.
//! - Name no plugin that holds the rules of the game, and not `DefaultPlugins`. The view brings what it needs of Bevy.
//! - Nothing that a plugin changes in the view gets into your scene file.

use std::{env, process};

use bevy::app::Plugins;

/// The app sets this for a program that it starts as a view.
const VIEW: &str = "WRENSMITH_VIEW";

/// Shows the scenes of this game when Wrensmith started the program for that, and ends it after that. Otherwise this
/// returns at once, and the game goes on.
///
/// `plugins` are the ones that draw what your components look like. `view(())` names none.
pub fn view<M>(plugins: impl Plugins<M>) {
    if env::var_os(VIEW).is_none() {
        return;
    }
    let ending = wrensmith_engine::run(|app| {
        app.add_plugins(plugins);
    });
    #[expect(clippy::exit, reason = "the game must not start after its view")]
    process::exit(ending.code().into())
}
