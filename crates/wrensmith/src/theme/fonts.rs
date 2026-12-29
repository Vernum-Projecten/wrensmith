// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fonts that come with the app, so that it looks the same on every system.
//!
//! They hold Latin, Greek and Cyrillic. For Chinese, Japanese, Korean, Arabic, Hebrew, emoji
//! and other letters, each system adds its own fonts by itself.

use std::borrow::Cow;

use gpui_kit::App;

/// The font of the interface.
pub(crate) const INTERFACE: &str = "Inter";
/// The font of code, numbers in fields, and the terminal.
pub(crate) const CODE: &str = "JetBrains Mono";

/// One file for each weight, because GPUI on Linux draws a variable font in one weight only.
const FILES: [&[u8]; 8] = [
    include_bytes!("../../fonts/Inter-Regular.ttf"),
    include_bytes!("../../fonts/Inter-Medium.ttf"),
    include_bytes!("../../fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../fonts/Inter-Italic.ttf"),
    include_bytes!("../../fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../../fonts/JetBrainsMono-BoldItalic.ttf"),
];

/// Gives the fonts to GPUI. Call it before the first window opens.
///
/// Returns whether the system took them. Without them GPUI draws with a font of the system.
pub(crate) fn add(cx: &App) -> bool {
    let files = FILES.map(Cow::Borrowed).to_vec();
    cx.text_system().add_fonts(files).is_ok()
}
