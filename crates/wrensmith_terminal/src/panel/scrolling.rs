// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use gpui_kit::component::scroll::ScrollbarHandle;
use gpui_kit::{Bounds, Pixels, Point, Size, point, size};

use crate::paint::Cells;
use crate::paint::{many, whole};
use crate::screen::Frame;

#[derive(Default)]
struct Place {
    bounds: Bounds<Pixels>,
    line: Pixels,
    above: usize,
    below: usize,
    /// How many lines below the lowest one the person dragged the bar to.
    wanted: Option<usize>,
}

/// Lets the scrollbar of GPUI Kit move lines that this crate does not have as elements.
#[derive(Clone, Default)]
pub(super) struct Bar(Rc<RefCell<Place>>);

impl fmt::Debug for Bar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Bar")
    }
}

impl Bar {
    /// Takes over where the screen is now.
    pub(super) fn follow(&self, frame: &Frame, cells: Option<&Cells>) {
        let mut place = self.0.borrow_mut();
        if let Some(cells) = cells {
            place.bounds = Bounds::new(
                cells.origin,
                size(
                    cells.size.width * many(cells.columns),
                    cells.size.height * many(cells.lines),
                ),
            );
            place.line = cells.size.height;
        }
        place.above = frame.above;
        place.below = frame.below;
    }

    /// Returns where the person dragged the bar, once.
    pub(super) fn take_wanted(&self) -> Option<usize> {
        self.0.borrow_mut().wanted.take()
    }
}

impl ScrollbarHandle for Bar {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().bounds
    }

    fn offset(&self) -> Point<Pixels> {
        let place = self.0.borrow();
        point(Pixels::ZERO, place.line * -many(place.above))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut place = self.0.borrow_mut();
        let all = place.above.saturating_add(place.below);
        if place.line > Pixels::ZERO {
            let above = whole((offset.y / -place.line).round()).min(all);
            place.wanted = Some(all.saturating_sub(above));
            // The bar follows the hand before the screen does.
            place.above = above;
            place.below = all.saturating_sub(above);
        }
    }

    fn content_size(&self) -> Size<Pixels> {
        let place = self.0.borrow();
        let lines = many(place.above.saturating_add(place.below));
        size(
            place.bounds.size.width,
            place.bounds.size.height + place.line * lines,
        )
    }
}
