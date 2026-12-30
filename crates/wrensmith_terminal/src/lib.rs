// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The terminal of Wrensmith, in which any command line tool runs as it is.
//!
//! [`TerminalPanel`] is a view for a panel of the main window, with one program in it. Call [`init`]
//! once, after `gpui_kit::init`. The program itself is started by `wrensmith_process`, so it ends
//! with the app.
//!
//! What a program writes is foreign text. Nothing here reads it for another purpose than showing
//! it, and none of it is stored or logged.
//!
//! - `input`: keys, the mouse and pasted text, as a program expects them
//! - `look`: colors from the theme of the app, with enough contrast
//! - `paint`: draws the screen
//! - `panel`: the view, with its commands and questions
//! - `preferences`: what a person chose for every terminal
//! - `running`: the threads that serve a program
//! - `screen`: what the program wrote, and what it may do with the terminal
//! - `words`: the texts of the interface

mod input;
mod look;
mod paint;
mod panel;
mod preferences;
mod running;
mod screen;
mod words;

use gpui_kit::App;

pub use panel::{
    Find, FindNext, FindPrevious, ForgetLinesAbove, OpenLink, Run, SelectWithKeyboard, StartAgain,
    State, TerminalEvent, TerminalPanel,
};
pub use preferences::Preferences;

rust_i18n::i18n!("locales", fallback = "en");

/// Prepares the app for terminals. Call it once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    panel::bind(cx);
}
