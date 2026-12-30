// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::term::TermMode;

/// Holds what the program asked of the terminal, as far as it changes what the person can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Modes {
    pub(super) term: TermMode,
    /// The program can tell every key apart.
    pub(super) tells_apart: bool,
}

impl Modes {
    fn has(self, mode: TermMode) -> bool {
        self.term.contains(mode)
    }

    pub(crate) fn tells_keys_apart(self) -> bool {
        self.tells_apart
    }

    /// The arrow keys send something else, for a program that fills the screen.
    pub(crate) fn has_program_arrows(self) -> bool {
        self.has(TermMode::APP_CURSOR)
    }

    /// The program can tell pasted text from typed text.
    pub(crate) fn knows_pasting(self) -> bool {
        self.has(TermMode::BRACKETED_PASTE)
    }

    pub(crate) fn wants_focus(self) -> bool {
        self.has(TermMode::FOCUS_IN_OUT)
    }

    /// The program gets the mouse, unless the person holds Shift.
    pub(crate) fn wants_mouse(self) -> bool {
        self.term.intersects(TermMode::MOUSE_MODE)
    }

    pub(crate) fn wants_dragging(self) -> bool {
        self.term
            .intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
    }

    pub(crate) fn wants_moving(self) -> bool {
        self.has(TermMode::MOUSE_MOTION)
    }

    pub(crate) fn has_long_mouse_reports(self) -> bool {
        self.has(TermMode::SGR_MOUSE)
    }

    pub(crate) fn has_wide_mouse_reports(self) -> bool {
        self.has(TermMode::UTF8_MOUSE)
    }

    /// The program has the whole screen, and there is nothing above it.
    pub(crate) fn fills_the_screen(self) -> bool {
        self.has(TermMode::ALT_SCREEN)
    }

    /// The wheel moves the program, which gets it as arrow keys.
    pub(crate) fn scrolls_with_arrows(self) -> bool {
        self.has(TermMode::ALT_SCREEN) && self.has(TermMode::ALTERNATE_SCROLL)
    }
}
