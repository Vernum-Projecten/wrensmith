// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{Key, Point, Text, ViewSize};

/// The number of an input. Later inputs have higher ones, and a picture says which it shows.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[serde(transparent)]
pub struct InputNumber(pub(crate) u64);

impl InputNumber {
    /// Returns the number itself. It is 0 before the first input.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl From<u64> for InputNumber {
    fn from(number: u64) -> Self {
        Self(number)
    }
}

impl fmt::Display for InputNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What the user does with the view.
///
/// Inputs arrive in their order, also between questions. When the engine is slow, only the
/// newest of several [`View`](Self::View) or [`PointerMoved`](Self::PointerMoved) in a row
/// arrives.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Input {
    /// The view has this size from now on. The engine draws a picture for it as soon as it can,
    /// also when the size stays the same.
    View {
        /// The new size.
        size: ViewSize,
    },
    /// The pointer is at another place.
    PointerMoved {
        /// Where it is.
        to: Point,
    },
    /// The pointer left the view.
    PointerLeft {},
    /// A mouse button went down or up, where the pointer is.
    Button {
        /// Which one.
        button: Button,
        /// Whether it is down.
        down: bool,
    },
    /// The wheel or the touchpad moved, where the pointer is.
    Wheel {
        /// How far. To the right and down is positive.
        by: Scroll,
    },
    /// A key went down or up.
    Key {
        /// Which one.
        key: Key,
        /// Whether it is down.
        down: bool,
        /// Whether the system repeats it because it stays down.
        #[serde(default)]
        again: bool,
    },
    /// Other modifier keys are down than before.
    Modifiers {
        /// The ones that are down now.
        down: Modifiers,
    },
    /// The user typed a text, also with an input method. It comes beside the keys.
    Text {
        /// What was typed.
        text: Text,
    },
    /// The keyboard belongs to the view, or not any more. Without it, no key is down.
    Focus {
        /// Whether the view has it.
        has: bool,
    },
    /// Some inputs were lost, because the engine did not get to them for a long time.
    /// No key and no button is down from here on.
    ///
    /// The newest [`View`](Self::View), [`Focus`](Self::Focus) and
    /// [`Modifiers`](Self::Modifiers), and the place of the pointer, are never lost. The ones
    /// that waited come after this.
    AllReleased {},
}

/// A button of the mouse.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Button {
    /// The main one.
    Left,
    /// The one for menus.
    Right,
    /// The wheel.
    Middle,
    /// The side button for going back.
    Back,
    /// The side button for going forward.
    Forward,
}

/// How far a wheel or touchpad moved.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Scroll {
    /// In lines, from a wheel with steps.
    Lines {
        /// How many.
        by: Point,
    },
    /// In pixels, from a touchpad.
    Pixels {
        /// How many.
        by: Point,
    },
}

/// The modifier keys that are down.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each key is up or down by itself"
)]
pub struct Modifiers {
    /// Control.
    #[serde(default)]
    pub control: bool,
    /// Alt, which is Option on a Mac.
    #[serde(default)]
    pub alt: bool,
    /// Shift.
    #[serde(default)]
    pub shift: bool,
    /// Command on a Mac, and the key with the logo elsewhere.
    #[serde(default)]
    pub platform: bool,
}
