// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menus of the bar, and the places in them.

use gpui_kit::SharedString;

use crate::APP_NAME;
use crate::language::Text;

/// A menu of the bar, in the order of the bar.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MenuName {
    /// The menu with the name of the app, which only macOS has.
    App,
    /// Projects, scenes and files.
    File,
    /// Changes to what is selected.
    Edit,
    /// New things in the scene.
    Add,
    /// What the window shows.
    View,
    /// Playing and building the game.
    Game,
    /// Work of an agent.
    Task,
    /// Commits, branches and the history of the project.
    Git,
    /// Other programs and helpers.
    Tools,
    /// The windows of the app.
    Window,
    /// Help and facts about the app.
    Help,
}

impl MenuName {
    pub(super) const ALL: [Self; 11] = [
        Self::App,
        Self::File,
        Self::Edit,
        Self::Add,
        Self::View,
        Self::Game,
        Self::Task,
        Self::Git,
        Self::Tools,
        Self::Window,
        Self::Help,
    ];

    /// Returns the name of the menu in the current language.
    #[must_use]
    pub fn text(self) -> SharedString {
        match self {
            Self::App => APP_NAME.into(),
            Self::File => Text::new("menu.file.title").into(),
            Self::Edit => Text::new("menu.edit.title").into(),
            Self::Add => Text::new("menu.add.title").into(),
            Self::View => Text::new("menu.view.title").into(),
            Self::Game => Text::new("menu.game.title").into(),
            Self::Task => Text::new("menu.task.title").into(),
            Self::Git => Text::new("menu.git.title").into(),
            Self::Tools => Text::new("menu.tools.title").into(),
            Self::Window => Text::new("menu.window.title").into(),
            Self::Help => Text::new("menu.help.title").into(),
        }
    }
}

/// Where an item stands: its menu, its group and its place in that group.
///
/// A line separates two groups. The numbers leave room for items of later features.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Place(pub MenuName, pub u16, pub u16);
