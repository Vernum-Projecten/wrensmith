// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files of the open project, and the scenes that are open in it.
//!
//! A scene is a `.bsn` file. `wrensmith_scene` holds it as a document with its list of undo, and
//! what this engine cannot understand stays in there. Bevy 0.20 has no loader for such a file, so
//! [`value`] turns the values into those of Bevy. The things in the world follow the document, and
//! only for the scene that is in the view.

mod copy;
mod files;
mod letters;
mod limits;
mod loading;
mod model;
#[cfg(test)]
mod models_of_bevy;
mod open;
mod picture;
mod problems;
mod read;
mod refused;
mod shapes;
mod shown;
mod source;
mod sprites;
#[cfg(test)]
mod tests;
mod types;
mod value;

use bevy::app::{App, Plugin};
use bevy::asset::{AssetPlugin, UnapprovedPathMode};
use bevy::utils::default;

pub(crate) use copy::{
    SceneCopy, change, complete, document_of, forget, has_version, hide, in_view, put_back, show,
};
pub(crate) use files::Files;
pub(crate) use loading::{FILE_THREADS, Loading, SLOW, Signal, Stuck};
#[cfg(test)]
pub(crate) use open::opened;
pub(crate) use open::{
    Opened, Scenes, add, close, close_all, edit, show_open, split_done, tell_problem,
};
pub(crate) use problems::Problems;
pub(crate) use read::{
    describe, explain_mistake, find, read, refuse_file, refuse_folder, refuse_project, too_large,
};
pub(crate) use shown::ShownScene;
pub(crate) use types::KnownTypes;

use crate::gaze::Kept;
use crate::select::Selected;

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
        app.init_resource::<Scenes>()
            .init_resource::<SceneCopy>()
            .init_resource::<ShownScene>()
            .init_resource::<Selected>()
            .init_resource::<Kept>();
        problems::add_to(app);
        refused::add_to(app);
        shapes::add_to(app);
        shown::add_to(app);
        sprites::add_to(app);
        letters::add_to(app);
    }
}
