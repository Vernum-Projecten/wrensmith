// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How large the sides are in the room that there is.
//!
//! A layout keeps the sizes that a person wants at a text size of 100%. The window can be too
//! small for them. The sides then get smaller, and at last one of them closes, so that the
//! middle always has room. What the person wants stays, and comes back with the room.

use gpui_kit::{Pixels, Size};

use super::shape::pixels;
use crate::panels::Side;

/// What a person wants of one side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wanted {
    /// The width or height at a text size of 100%.
    pub(crate) size: Pixels,
    pub(crate) is_open: bool,
}

/// What a person wants of all three.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sides {
    pub(crate) left: Wanted,
    pub(crate) right: Wanted,
    pub(crate) bottom: Wanted,
    /// The one of left and right that stays when there is no room for both.
    pub(crate) first: Side,
    /// The person opened the bottom although there is little room.
    pub(crate) bottom_first: bool,
}

impl Sides {
    pub(crate) fn get(&self, side: Side) -> Option<Wanted> {
        match side {
            Side::Left => Some(self.left),
            Side::Right => Some(self.right),
            Side::Bottom => Some(self.bottom),
            Side::Middle => None,
        }
    }

    pub(crate) fn get_mut(&mut self, side: Side) -> Option<&mut Wanted> {
        match side {
            Side::Left => Some(&mut self.left),
            Side::Right => Some(&mut self.right),
            Side::Bottom => Some(&mut self.bottom),
            Side::Middle => None,
        }
    }

    /// Notes that the person opened this side, so that it wins from the others.
    pub(crate) fn prefer(&mut self, side: Side) {
        match side {
            Side::Left | Side::Right => self.first = side,
            Side::Bottom => self.bottom_first = true,
            Side::Middle => {}
        }
    }
}

/// The part of the window that the panels share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Room {
    pub(crate) size: Size<Pixels>,
    /// How much larger than 100% the interface is.
    pub(crate) scale: f32,
}

/// The sizes of the open sides, in pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fitted {
    pub(crate) left: Option<Pixels>,
    pub(crate) right: Option<Pixels>,
    pub(crate) bottom: Option<Pixels>,
}

impl Fitted {
    pub(crate) fn set(&mut self, side: Side, extent: Option<Pixels>) {
        match side {
            Side::Left => self.left = extent,
            Side::Right => self.right = extent,
            Side::Bottom => self.bottom = extent,
            Side::Middle => {}
        }
    }

    pub(crate) fn get(&self, side: Side) -> Option<Pixels> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
            Side::Bottom => self.bottom,
            Side::Middle => None,
        }
    }
}

/// The least width that the middle asks for, at a text size of 100%.
const MIDDLE_WIDTH: f32 = 480.;
/// The same for its height.
const MIDDLE_HEIGHT: f32 = 300.;
/// The part of the width that the middle has in a window with less room than that.
const PART_OF_WIDTH: f32 = 0.55;
/// The same for its height.
const PART_OF_HEIGHT: f32 = 0.5;
/// The bottom opens by itself only when the middle keeps this part. A person who opens it wants to read it.
const PART_BY_ITSELF: f32 = 0.6;
/// The least size of a side at 100%. Tabs and a list are still useful in it.
const LEAST: f32 = 180.;
/// Two sides stand beside each other only when each of them gets this width at 100%.
const LEAST_OF_TWO: f32 = 220.;
/// No side becomes smaller than this at any text size, because GPUI Kit does not allow it.
const FLOOR: f32 = 100.;

impl Room {
    /// Returns the size that the sides leave to the middle.
    pub(crate) fn middle(&self) -> Size<Pixels> {
        let width = pixels(MIDDLE_WIDTH * self.scale);
        let height = pixels(MIDDLE_HEIGHT * self.scale);
        Size {
            width: width.min(self.size.width * PART_OF_WIDTH),
            height: height.min(self.size.height * PART_OF_HEIGHT),
        }
    }
}

/// Divides the room.
pub(crate) fn fit(sides: &Sides, room: Room) -> Fitted {
    let middle = room.middle();
    let least = pixels((LEAST * room.scale).max(FLOOR));
    let free = (room.size.width - middle.width).max(pixels(FLOOR));
    let open = |wanted: Wanted| wanted.is_open.then_some(wanted.size * room.scale);
    let alone = |size: Pixels| size.max(least).min(free);
    let (left, right) = match (open(sides.left), open(sides.right)) {
        (Some(left), Some(right)) if pixels(LEAST_OF_TWO * 2. * room.scale) > free => {
            match sides.first {
                Side::Left => (Some(alone(left)), None),
                _ => (None, Some(alone(right))),
            }
        }
        (Some(left), Some(right)) => {
            let (left, right) = (left.max(least), right.max(least));
            let share = (free / (left + right)).min(1.);
            let left = (left * share).max(least).min(free - least);
            (Some(left), Some(right.min(free - left)))
        }
        (left, right) => (left.map(alone), right.map(alone)),
    };
    let free = room.size.height - middle.height;
    let wanted = pixels(MIDDLE_HEIGHT * room.scale).min(room.size.height * PART_BY_ITSELF);
    let bottom = open(sides.bottom)
        .filter(|_| sides.bottom_first || room.size.height - wanted >= least)
        .map(|size| size.max(least).min(free.max(pixels(FLOOR))));
    Fitted {
        left,
        right,
        bottom,
    }
}
