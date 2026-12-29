// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

/// The largest distance that counts. Screens are far smaller, and a damaged file is not.
const FARTHEST: f32 = 1_000_000.0;

/// A position and size in the units of the windowing library, which can have a fraction.
///
/// All numbers are finite and in a sane range, and a size is never negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl Rect {
    /// Makes a rectangle, or nothing when a number is not usable.
    #[must_use]
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Option<Self> {
        let position = -FARTHEST..=FARTHEST;
        let size = 0.0..=FARTHEST;
        let usable = position.contains(&x)
            && position.contains(&y)
            && size.contains(&width)
            && size.contains(&height);
        usable.then_some(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// Returns the left side.
    #[must_use]
    pub const fn x(&self) -> f32 {
        self.x
    }

    /// Returns the top side.
    #[must_use]
    pub const fn y(&self) -> f32 {
        self.y
    }

    /// Returns the width.
    #[must_use]
    pub const fn width(&self) -> f32 {
        self.width
    }

    /// Returns the height.
    #[must_use]
    pub const fn height(&self) -> f32 {
        self.height
    }

    pub(super) fn right(&self) -> f32 {
        self.x + self.width
    }

    pub(super) fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// Returns the width and height of the part that two rectangles share.
    pub(super) fn shared(&self, other: &Self) -> (f32, f32) {
        let width = self.right().min(other.right()) - self.x.max(other.x);
        let height = self.bottom().min(other.bottom()) - self.y.max(other.y);
        (width.max(0.0), height.max(0.0))
    }

    /// Makes the rectangle larger when it is smaller than this.
    pub(super) fn at_least(self, width: f32, height: f32) -> Self {
        Self {
            width: self.width.max(width),
            height: self.height.max(height),
            ..self
        }
    }

    /// Moves the rectangle into another one, and makes it smaller when it does not fit.
    pub(super) fn into_rect(self, around: &Self) -> Self {
        let width = self.width.min(around.width);
        let height = self.height.min(around.height);
        Self {
            x: self.x.min(around.right() - width).max(around.x),
            y: self.y.min(around.bottom() - height).max(around.y),
            width,
            height,
        }
    }

    /// Moves the rectangle as far as `from` has to move to get to `to`.
    pub(super) fn moved(self, from: &Self, to: &Self) -> Self {
        Self {
            x: self.x - from.x + to.x,
            y: self.y - from.y + to.y,
            ..self
        }
    }
}

/// A screen that is connected now.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// The name of the screen, as the system gives it.
    pub id: String,
    /// Position and size of the whole screen.
    pub bounds: Rect,
    /// The part without the menu bar, taskbar or dock. Use `bounds` when it is not known.
    pub usable: Rect,
}
