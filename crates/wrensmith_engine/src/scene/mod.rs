// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files of the open project, and the scene in the view.
//!
//! The app holds the scenes, and here is a copy of the one in front (ADR 0048). `wrensmith_scene` has it as a
//! document, and the things in the world follow that. Bevy 0.20 has no loader for a `.bsn` file, so
//! `wrensmith_loader` turns the values into those of Bevy.

mod changed;
mod copy;
mod directx;
mod explain;
mod files;
mod letters;
mod limits;
mod loading;
mod model;
#[cfg(test)]
mod models_of_bevy;
mod picture;
mod problems;
mod refused;
mod shapes;
mod shown;
mod source;
#[cfg(test)]
mod tests;
mod types;

use bevy::app::{App, Plugin};
use bevy::asset::{AssetPlugin, UnapprovedPathMode};
use bevy::ecs::world::World;
use bevy::utils::default;

pub(crate) use copy::{
    SceneCopy, change, complete, document_of, forget, forget_all, has_only_bevy, has_version,
    in_view, put_back, read_values, show,
};
pub(crate) use explain::refuse_project;
#[cfg(feature = "own")]
pub(crate) use files::ASSETS;
pub(crate) use files::Files;
pub(crate) use loading::{FILE_THREADS, Loading, SLOW, Signal, Stuck};
#[cfg(feature = "own")]
pub(crate) use problems::explain as explain_file;
pub(crate) use problems::{Problems, file_of, tell_about_the_folder};
#[cfg(feature = "own")]
pub(crate) use shapes::leave_out_missing;
pub(crate) use shown::ShownScene;
#[cfg(test)]
pub(crate) use source::Loader;

use crate::gaze::{Kept, Through};
use crate::select::{HiddenOrLocked, Selected};

/// Returns where the paths in a scene lead now.
pub(crate) fn files_now(world: &World) -> wrensmith_loader::values::Files {
    source::Loader::of(world).now()
}

pub(crate) struct ScenePlugin;

impl ScenePlugin {
    /// Makes the files of the project the ones that Bevy loads. Add it before [`AssetPlugin`].
    pub(crate) const fn sources(files: Files) -> impl Plugin {
        source::SourcePlugin(files)
    }

    pub(crate) fn assets() -> AssetPlugin {
        AssetPlugin {
            // A game finds its files as they are, and so does the engine.
            use_asset_processor_override: Some(false),
            watch_for_changes_override: Some(false),
            // Bevy only writes to its log when a path leads out of the folder. `Files` refuses
            // the same paths, and links that do it too, and then the user hears of it.
            unapproved_path_mode: UnapprovedPathMode::Allow,
            ..default()
        }
    }
}

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneCopy>()
            .init_resource::<ShownScene>()
            .init_resource::<Selected>()
            .init_resource::<HiddenOrLocked>()
            .init_resource::<Kept>()
            .init_resource::<Through>();
        problems::add_to(app);
        refused::add_to(app);
        shapes::add_to(app);
        shown::add_to(app);
        directx::add_to(app);
        letters::add_to(app);
    }

    fn finish(&self, app: &mut App) {
        wrensmith_loader::parts::add_to(app);
    }
}
