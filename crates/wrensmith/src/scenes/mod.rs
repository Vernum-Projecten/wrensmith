// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes of a project: the list of them, and a tab with the 3D view for each open one.
//!
//! - `list`: the panel with every scene of the game
//! - `look`: finds the scenes on the disk
//! - `open`: the scenes that are open, with the desk that holds them
//! - `manage`: makes, renames, copies and deletes them
//! - `view`: the tab of one scene
//! - `tools`: the handles that move, turn and scale
//! - `inputs`: what a person does in it with the pointer and the keys
//! - `card`: what stands in that tab while there is no picture
//! - `add`: the window with what a person can put into a scene
//! - `parts`: the window with every component that a thing can get
//! - `commands`: saving, undo and redo
//! - `compare`: what a scene and its file have that differs, and the choice to keep both
//! - `gone`: what the tab, and the bar at the bottom, say when the file of a scene is gone
//! - `unsaved`: the question before unsaved work goes, and the work of a project that another folder took the place of
//! - `reasons`: what the engine has to say about a scene and its files, in the words of the app
//! - `words`: what the app says about the engine

pub(crate) mod add;
pub(crate) mod before_play;
mod cameras;
mod card;
mod circle;
pub(crate) mod commands;
mod compare;
mod gone;
pub(crate) mod hidden;
mod inputs;
mod keys;
mod list;
pub(crate) mod look;
pub(crate) mod manage;
mod menu;
pub(crate) mod open;
pub(crate) mod parts;
mod pointing;
pub(crate) mod reasons;
pub(crate) mod report;
mod small;
pub(crate) mod things;
mod through;
pub(crate) mod tools;
pub(crate) mod unsaved;
pub(crate) mod unseen;
mod view;
mod words;

use gpui_kit::assets::IconName;
use gpui_kit::{App, AppContext, SharedString};
use wrensmith_link::message::PathInProject;
use wrensmith_project::Foreign;

use crate::language::Text;
use crate::panels::{self, PanelKind, Side, documents};
use crate::projects;

/// The kind of these tabs. It stands in the layouts of people.
const SCENE: &str = "scene";

pub(crate) fn add_panels(cx: &mut App) {
    let title = Text::new("panel.scenes");
    let build = list::SceneList::new;
    panels::add(
        PanelKind::of_project("scenes", title, Side::Left, 20, build).icon(IconName::Folder),
        cx,
    );
    gone::add(cx);
    commands::add(cx);
    documents::add(
        SCENE,
        |file, window, cx| {
            let scene = PathInProject::try_from(file.to_owned()).ok()?;
            let project = projects::of_window(window, cx)?;
            Some(cx.new(|cx| view::SceneView::new(project, scene, window, cx)))
        },
        cx,
    );
}

/// Returns the name of the tab of a scene.
pub(crate) fn tab(scene: &PathInProject) -> SharedString {
    documents::name(SCENE, scene.as_str())
}

/// Returns the name of a scene for the screen, without its folders.
pub(crate) fn name(scene: &PathInProject) -> String {
    let path = scene.as_str();
    Foreign::<String>::from(path.rsplit('/').next().unwrap_or(path)).to_string()
}
