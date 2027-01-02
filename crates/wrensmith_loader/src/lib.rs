// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Loads the `.bsn` scenes of a game made with Bevy 0.20.
//!
//! Bevy can include a scene file, and has no loader for one before version 0.21. [`BsnPlugin`]
//! brings it, in the place that Bevy has for it: a file becomes a
//! [`ScenePatch`](bevy::scene::ScenePatch). So a game uses only the ways of Bevy, and when Bevy
//! loads these files itself, the line with this plugin goes and nothing else changes.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use wrensmith_loader::BsnPlugin;
//!
//! fn play(app: &mut App) {
//!     app.add_plugins(BsnPlugin).add_systems(Startup, first_scene);
//! }
//!
//! fn first_scene(mut commands: Commands) {
//!     commands.queue_spawn_scene(bsn! { :"scenes/first.bsn" });
//! }
//! ```
//!
//! # What a file does
//!
//! - A component needs `#[derive(Reflect)]` and `#[reflect(Component)]`. With `Default` in the
//!   second one too, a file can leave out values.
//! - A part that the game does not know, or a value that does not fit, is left out. The log names
//!   the file and the line, and everything else is there. The server of a game can run without the
//!   parts of Bevy that draw. They are left out there, and that is no error.
//! - A list of values is `wrensmith_loader::List(1, 2)`, because Bevy has no form for one yet. It is for each type with
//!   rows, and takes the place of the whole list that was there. In a map each row is a `wrensmith_loader::Pair("egg", 0.5)`.
//!   These two names are only for files. There are no such types in Rust.
//! - `:"tree.bsn"` starts a thing from another file, and what stands behind it goes over that.
//! - A file with several things at the top becomes one entity with these things in it. It has a
//!   place, so they stand where the file says.
//! - A changed file shows at once when the variable `WRENSMITH_FOLLOW` is set while the game starts, or when Bevy watches
//!   the files (its feature `file_watcher`). Wrensmith sets it for a game that it starts. Pictures and models show too,
//!   and a game without it does no work for this. The next part says what the game keeps.
//! - Another scene is a file of the same assets. A path that leads out of them is left out, and a file is
//!   refused when it gets too large or too deep with the scenes in it.
//!
//! # Parts of Bevy that need a feature
//!
//! Bevy does not list each of its components as one that a file can name. This crate adds those that are
//! missing, such as `LensDistortion`. They stand behind features with the names of Bevy, here
//! `bevy_post_process`, so a game without them builds nothing more.
//!
//! # Who wins when a file changes
//!
//! What changed in the file comes from the file, also when the game changed or added it in the meantime.
//! What is the same in the file stays as the game has it.
//!
//! - This counts for each component as a whole, and for the name of a thing. A thing with another name is
//!   a new one, apart from the first thing.
//! - What a component of the file needs, such as a `Transform`, comes and goes with it. While something in the file
//!   still brings it with the same value, it stays as the game has it, also when its lines have another order.
//! - What Rust code puts around a file when it is spawned, as in `bsn! { :"tree.bsn" Size { x: 2.0 } }`, stays
//!   for good. Everything that comes after the event [`Ready`](bevy::scene::Ready) is the game.
//!
//! # What is different from the loader that Bevy plans
//!
//! - Bevy refuses a whole file for one unknown part.
//! - A component in Rust code behind a file, as in `bsn! { :"tree.bsn" Size { x: 2.0 } }`, goes
//!   over the whole component of the file. Bevy 0.20 has no way to find the values in it.
//! - A template behind `@` or `~` is left out, because a file cannot name a function of the game.

mod build;
mod compile;
mod flat;
mod follow;
#[doc(hidden)]
pub mod host;
mod left_out;
mod loader;
#[doc(hidden)]
pub mod parts;
mod place;
mod relation;
mod reload;
mod required;
mod settings;
mod size;
#[cfg(test)]
mod tests;
#[doc(hidden)]
pub mod values;

use bevy::app::{App, Plugin, SceneSpawnerSystems, SpawnScene};
use bevy::asset::AssetApp as _;
use bevy::ecs::schedule::IntoScheduleConfigs as _;

pub use loader::{BsnLoader, BsnLoaderError};
pub use settings::SceneSettings;
pub use size::TooLarge;

/// Loads `.bsn` files as scenes of Bevy. Add it after `DefaultPlugins`.
#[derive(Clone, Copy, Debug, Default)]
pub struct BsnPlugin;

impl Plugin for BsnPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<build::Unfinished>()
            .init_resource::<reload::Missing>()
            .register_type::<SceneSettings>()
            .init_asset_loader::<BsnLoader>()
            .add_systems(
                SpawnScene,
                (reload::follow_files, reload::await_missing)
                    .after(SceneSpawnerSystems::SceneSpawn),
            );
        if std::env::var_os(follow::VARIABLE).is_some() {
            follow::start(app);
        }
    }

    fn finish(&self, app: &mut App) {
        parts::add_to(app);
    }
}
