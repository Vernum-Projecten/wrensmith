// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Wrensmith app: its windows, panels and menus.

mod about;
mod already_open;
mod app;
mod assets;
pub mod bars;
mod bevy_names;
mod computer;
mod editor_settings;
mod engine;
mod home;
mod inspector;
mod kinds;
mod language;
mod layouts;
pub mod menus;
mod messages;
mod moments;
mod opening;
mod palette;
pub mod panels;
mod pieces;
mod preferences;
mod process;
mod project;
mod project_menu;
mod projects;
mod recovery;
mod saving;
mod scene_tree;
mod scenes;
mod tasks;
pub mod theme;
mod tools;
mod updates;
mod window;
mod work;
mod workspace;

pub use about::About;
pub use app::{Icons, StartError, add_items, open_in, open_with, run, start};
pub use editor_settings::EditorSettings;
pub use engine::small_picture;
pub use language::{Text, UnknownLanguage, set_language};
pub use moments::Writing;
pub use tools::{Disk, Outside, Trash};
pub use updates::{CheckForUpdates, NewUpdater, Tell, Updater};
pub use window::{CloseWindow, MainWindow};

/// The permanent id of the app on every system (ADR 0028). A development build has its own.
pub const APP_ID: &str = wrensmith_project::Build::current().app_id();

/// The name of the app, which is the same in every language.
pub(crate) const APP_NAME: &str = "Wrensmith";

#[cfg(debug_assertions)]
rust_i18n::i18n!("locales", fallback = "en", backend = language::TestLanguage);
#[cfg(not(debug_assertions))]
rust_i18n::i18n!("locales", fallback = "en");
