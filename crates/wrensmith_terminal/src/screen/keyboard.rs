// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::vte::ansi::{KeyboardModes, KeyboardModesApplyBehavior};

/// How many modes a program can put on top of each other. The oldest goes when there are more.
const DEEPEST: usize = 32;

/// Holds how the program wants to hear about keys.
///
/// The normal and the alternate screen each have their own, as the protocol asks.
/// `alacritty_terminal` has them too, but there 4096 of them end the app.
/// <https://sw.kovidgoyal.net/kitty/keyboard-protocol/>
#[derive(Default)]
pub(super) struct Keyboards {
    normal: Vec<bool>,
    alternate: Vec<bool>,
}

impl Keyboards {
    /// Says whether a program can tell every key apart, such as Escape and an arrow.
    pub(super) fn tells_apart(&self, alternate: bool) -> bool {
        let modes = if alternate {
            &self.alternate
        } else {
            &self.normal
        };
        modes.last().copied().unwrap_or_default()
    }

    fn of(&mut self, alternate: bool) -> &mut Vec<bool> {
        if alternate {
            &mut self.alternate
        } else {
            &mut self.normal
        }
    }

    pub(super) fn push(&mut self, alternate: bool, modes: KeyboardModes) {
        let stack = self.of(alternate);
        if stack.len() >= DEEPEST {
            stack.remove(0);
        }
        stack.push(wants(modes));
    }

    pub(super) fn pop(&mut self, alternate: bool, count: u16) {
        let stack = self.of(alternate);
        stack.truncate(stack.len().saturating_sub(count.into()));
    }

    pub(super) fn set(
        &mut self,
        alternate: bool,
        modes: KeyboardModes,
        how: KeyboardModesApplyBehavior,
    ) {
        let now = self.tells_apart(alternate);
        let wanted = wants(modes);
        let new = match how {
            KeyboardModesApplyBehavior::Replace => wanted,
            KeyboardModesApplyBehavior::Union => now || wanted,
            KeyboardModesApplyBehavior::Difference => now && !wanted,
        };
        let stack = self.of(alternate);
        stack.pop();
        stack.push(new);
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Of the five parts of the protocol, this one is enough to tell every key apart. A program asks
/// which parts it got.
fn wants(modes: KeyboardModes) -> bool {
    modes.contains(KeyboardModes::DISAMBIGUATE_ESC_CODES)
}
