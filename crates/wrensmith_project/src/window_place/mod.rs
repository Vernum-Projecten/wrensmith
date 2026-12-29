// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where a window was, so that it opens there again.
//!
//! [`WindowFile`] keeps one place for each project, and one for the app without a project.
//! [`WindowPlace::fit`] puts a place back on a screen that exists.

mod file;
mod fit;
mod screen;
#[cfg(test)]
mod tests;

pub use file::{WindowFile, WindowFileError, WindowOwner, WindowPlaces};
pub use fit::WindowLimits;
pub use screen::{Rect, Screen};

/// How a window fills its screen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowMode {
    /// It has its own position and size.
    Normal,
    /// It fills the screen and keeps its title bar.
    Maximized,
    /// It covers the whole screen.
    FullScreen,
}

/// The place of a window, and the screen that it was on.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowPlace {
    /// Position and size. For a window that fills its screen, those it returns to.
    pub bounds: Rect,
    /// How the window fills the screen.
    pub mode: WindowMode,
    /// The name of the screen, as the system gives it.
    pub screen_id: String,
    /// Position and size of that screen.
    pub screen_bounds: Rect,
}
