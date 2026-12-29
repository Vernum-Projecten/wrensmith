// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Wrensmith app: its windows, panels and menus.

mod about;
mod app;
mod language;
pub mod menus;
pub mod theme;
mod window;

pub use about::About;
pub use app::{StartError, add_items, run, start};
pub use language::{Text, UnknownLanguage, set_language};
pub use window::{CloseWindow, MainWindow};

/// The permanent id of the app on every system (ADR 0028).
pub const APP_ID: &str = "eu.wrensmith.Wrensmith";

/// The name of the app, which is the same in every language.
pub(crate) const APP_NAME: &str = "Wrensmith";

#[cfg(debug_assertions)]
rust_i18n::i18n!("locales", fallback = "en", backend = language::TestLanguage);
#[cfg(not(debug_assertions))]
rust_i18n::i18n!("locales", fallback = "en");
