// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Brings the window in line with what the person wants, in the room that there is.

use gpui_kit::component::dock::DockArea;
use gpui_kit::component::window_paddings;
use gpui_kit::{Context, Edges, Pixels, Size, Window};

use super::Workspace;
use crate::bars;
use crate::layouts::fit::{Room, fit};
use crate::layouts::shape::pixels;
use crate::panels::Side;
use crate::theme::{scaled, tab_bar_height};

/// GPUI Kit counts a closed side at its size when another one is dragged, so it gets the
/// smallest one.
const CLOSED: f32 = 1.;

/// Sizes closer than this are the same, after rounding.
const SAME: f32 = 0.5;

impl Workspace {
    /// Runs after every change, also those with the mouse.
    pub(super) fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.learn(cx);
        self.arrange(window, cx);
        self.save_soon(cx);
    }

    /// Takes over what the person did with the edges of the sides.
    pub(super) fn learn(&mut self, cx: &Context<Self>) {
        let Some(applied) = self.applied else {
            return;
        };
        let scale = scale(cx);
        for side in Side::ALL {
            let area = self.area.read(cx);
            let placement = side.placement();
            let (Some(size), before) = (area.dock_size(placement), applied.get(side)) else {
                continue;
            };
            let is_open = area.is_dock_open(placement);
            if !self.has_panels(side, cx) || (!is_open && before.is_none()) {
                continue;
            }
            let Some(wanted) = self.sides.get_mut(side) else {
                continue;
            };
            wanted.is_open = is_open;
            if is_open && before.is_none_or(|before| (before - size).abs() > pixels(SAME)) {
                wanted.size = size / scale;
            }
            if is_open && before.is_none() {
                self.sides.prefer(side);
            }
        }
    }

    /// Gives the splits of some sides the sizes that their shares mean in this window.
    fn divide_splits(&mut self, sides: &[Side], window: &mut Window, cx: &mut Context<Self>) {
        for side in sides {
            for split in self.splits(*side, cx) {
                self.area.update(cx, |area, cx| {
                    area.set_split_sizes(split.node, split.wanted, window, cx);
                });
            }
        }
    }

    /// Returns the size of a side, or of the middle, when it is open.
    pub(super) fn extent(&self, side: Side) -> Option<Size<Pixels>> {
        let (applied, room) = (self.applied?, self.room?.size);
        let beside = applied.left.unwrap_or_default() + applied.right.unwrap_or_default();
        let middle = room.width - beside;
        Some(match side {
            Side::Left | Side::Right => Size {
                width: applied.get(side)?,
                height: room.height,
            },
            Side::Bottom => Size {
                width: middle,
                height: applied.bottom?,
            },
            Side::Middle => Size {
                width: middle,
                height: room.height - applied.bottom.unwrap_or(self.strip.get()),
            },
        })
    }

    /// Shows what there is room for.
    pub(super) fn arrange(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut sides = self.sides;
        for side in Side::ALL {
            if !self.has_panels(side, cx)
                && let Some(wanted) = sides.get_mut(side)
            {
                wanted.is_open = false;
            }
        }
        let room = room(window, cx);
        let fitted = fit(&sides, room);
        // The tabs of a closed bottom stay, and a click on one opens it.
        self.strip.set(if self.has_panels(Side::Bottom, cx) {
            tab_bar_height(cx)
        } else {
            Pixels::ZERO
        });
        self.area.update(cx, |area, cx| {
            area.set_center_min_size(room.middle(), cx);
            for side in Side::ALL {
                apply(area, side, fitted.get(side), window, cx);
            }
            // The tabs that a person can take away depend on what is hidden.
            cx.notify();
        });
        let before = self.applied.replace(fitted);
        self.room = Some(room);
        // A closed side has no size, so the shares of a file wait until it opens. The middle is
        // always open, and new when the whole layout is.
        let opens = |side: &Side| match before {
            None => true,
            Some(before) => before.get(*side).is_none() && fitted.get(*side).is_some(),
        };
        let opened: Vec<_> = Side::ALL.into_iter().filter(opens).collect();
        self.divide_splits(&opened, window, cx);
        self.is_filled = self.is_filling(cx);
        for slot in self.slots.all() {
            let abilities = self.abilities(slot.read(cx).name(), cx);
            slot.update(cx, |slot, cx| slot.set_abilities(abilities, cx));
        }
        self.mark(window, cx);
        cx.notify();
    }
}

fn apply(
    area: &mut DockArea,
    side: Side,
    fitted: Option<Pixels>,
    window: &mut Window,
    cx: &mut Context<DockArea>,
) {
    let placement = side.placement();
    if side == Side::Middle || !area.has_dock(placement) {
        return;
    }
    let is_empty = area
        .layout(placement)
        .is_none_or(|tree| tree.panels().next().is_none());
    if is_empty {
        area.remove_dock(placement, window, cx);
        return;
    }
    if area.is_dock_open(placement) != fitted.is_some() {
        area.toggle_dock(placement, window, cx);
    }
    area.set_dock_size(placement, fitted.unwrap_or(pixels(CLOSED)), window, cx);
}

fn room(window: &Window, cx: &Context<Workspace>) -> Room {
    let size = inside(window.viewport_size(), window_paddings(window));
    Room {
        size: Size {
            width: size.width,
            height: (size.height - bars::height(cx)).max(Pixels::ZERO),
        },
        scale: scale(cx),
    }
}

/// Returns the part of a window that a person sees. On Linux its shadow counts as window too.
fn inside(window: Size<Pixels>, shadow: Edges<Pixels>) -> Size<Pixels> {
    Size {
        width: (window.width - shadow.left - shadow.right).max(Pixels::ZERO),
        height: (window.height - shadow.top - shadow.bottom).max(Pixels::ZERO),
    }
}

/// Returns how much larger than 100% the interface is.
pub(super) fn scale(cx: &Context<Workspace>) -> f32 {
    scaled(1., cx).into()
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Edges, Size};

    use super::{inside, pixels};

    #[test]
    fn the_shadow_of_a_window_is_no_room_for_panels() {
        let window = Size {
            width: pixels(840.),
            height: pixels(540.),
        };
        let seen = inside(window, Edges::all(pixels(20.)));
        assert_eq!((seen.width, seen.height), (pixels(800.), pixels(500.)));
        // A window at the edge of the screen has no shadow there.
        let shadow = Edges {
            left: pixels(0.),
            ..Edges::all(pixels(20.))
        };
        assert_eq!(inside(window, shadow).width, pixels(820.));
    }
}
