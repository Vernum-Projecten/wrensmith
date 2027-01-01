// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the system says about how an app has to look: contrast, light or dark, text size and motion.
//!
//! GPUI knows some of it already. What is missing here, or `None`, comes from GPUI and GPUI Kit.

use std::io;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

/// Is what the system asks for, as far as GPUI does not know it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemLook {
    /// How strong the contrast has to be.
    pub contrast: Contrast,
    /// Whether the system is light or dark. `None` on Linux, where GPUI knows it.
    pub brightness: Option<Brightness>,
    /// The size of text, where 1 is the usual one. `None` where GPUI knows it, or no system has it.
    pub text_size: Option<f32>,
    /// Whether things may move. `None` where GPUI Kit knows it.
    pub motion: Option<Motion>,
}

/// Says how strong the contrast of the system is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Contrast {
    /// The system does not tell apps, as on KDE, or it gave no answer yet.
    #[default]
    Unknown,
    /// The usual one.
    Normal,
    /// A strong one.
    Strong,
    /// A strong one with colours that the person chose, on Windows.
    Chosen(ChosenColours),
}

/// Says whether the system is light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brightness {
    /// Dark text on a light background.
    Light,
    /// Light text on a dark background.
    Dark,
}

/// Says whether the person wants things to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Things may move.
    Usual,
    /// As little as possible moves.
    Reduced,
}

/// Holds the colours of a contrast theme of Windows, each as red, green and blue.
///
/// They come in pairs, and only the two of a pair are sure to be readable together. Microsoft asks apps to
/// use them for these things and for nothing else.
/// <https://learn.microsoft.com/en-us/windows/apps/design/accessibility/high-contrast-themes>
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChosenColours {
    /// Behind text, links and what is off.
    pub background: [u8; 3],
    /// Text and borders on the background.
    pub text: [u8; 3],
    /// Links on the background, and nothing else.
    pub link: [u8; 3],
    /// What is off, on the background. It is not for text of less importance.
    pub disabled: [u8; 3],
    /// Behind what is selected, under the mouse, pressed or in progress.
    pub selection: [u8; 3],
    /// Text on a selection.
    pub selected_text: [u8; 3],
    /// Behind the text of a button, and of anything else that a person can use.
    pub button: [u8; 3],
    /// Text of a button.
    pub button_text: [u8; 3],
}

/// Asks the system, and never waits. It is `None` on Linux, where only [`follow`] has an answer.
///
/// Call it in the interface thread, because macOS tells light or dark only there. Call it again when a
/// window comes to the front, because not every change is told.
#[must_use]
pub fn at_once() -> Option<SystemLook> {
    system::at_once()
}

/// Calls `tell` in another thread each time the system changes, and on Linux also with the first answer.
///
/// On macOS it never does. There GPUI tells that the look of a window changed, also for the contrast, and
/// then [`at_once`] has the answer.
///
/// # Errors
///
/// Returns an error when the system gives no thread or no event for it.
pub fn follow(tell: impl Fn(SystemLook) + Send + Sync + 'static) -> io::Result<Following> {
    system::follow(tell).map(|held| Following { _held: held })
}

/// Hears changes of the system until it is dropped.
#[derive(Debug)]
pub struct Following {
    _held: system::Held,
}
