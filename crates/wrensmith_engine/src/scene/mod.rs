// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files of the open project, and the scenes that are open in it.
//!
//! A scene is a `.bsn` file. Bevy 0.20 has no loader for it, so `jackdaw_bsn` reads it, with the
//! parser that Bevy is getting. It keeps the file as a document, and what this engine cannot
//! understand stays in there. The things in the world are made from the document, and only for
//! the scene that is in the view.

mod document;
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
mod refused;
mod shapes;
mod shown;
#[cfg(test)]
mod tests;

use bevy::app::{App, Plugin};
use bevy::asset::{AssetPlugin, UnapprovedPathMode};
use bevy::utils::default;

#[cfg(test)]
pub(crate) use document::parse;
pub(crate) use document::{Document, explain_path, read};
pub(crate) use files::Files;
pub(crate) use loading::{FILE_THREADS, Loading, SLOW, Signal, Stuck};
pub(crate) use open::{Scenes, add, close, close_all, show_open};
pub(crate) use problems::{Problems, ReaderWords};
pub(crate) use shown::ShownScene;

pub(crate) struct ScenePlugin;

impl ScenePlugin {
    /// Makes the files of the project the ones that Bevy loads. Add it before [`AssetPlugin`].
    pub(crate) const fn sources(files: Files) -> impl Plugin {
        files::SourcePlugin(files)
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
        app.add_plugins(jackdaw_bsn::JackdawBsnPlugin)
            .init_resource::<Scenes>()
            .init_resource::<ShownScene>();
        problems::add_to(app);
        refused::add_to(app);
        shapes::add_to(app);
        letters::add_to(app);
    }
}
