// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Brings the window in line with what the person wants, in the room that there is.

use gpui_kit::component::dock::{DockArea, NodeId, PaneRef, PanelId};
use gpui_kit::component::window_paddings;
use gpui_kit::{App, Context, Edges, Focusable, Pixels, SharedString, Size, Window};

use super::Workspace;
use crate::bars;
use crate::layouts::fit::{Fitted, Room, Sides, fit};
use crate::layouts::shape::pixels;
use crate::panels::{BottomPlace, Side};
use crate::theme::scaled;

/// GPUI Kit counts a closed side at its size when another one is dragged, so it gets the
/// smallest one.
const CLOSED: f32 = 1.;

/// Sizes closer than this are the same, after rounding.
const SAME: f32 = 0.5;

impl Workspace {
    /// Runs after every change, also those with the mouse.
    pub(super) fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.learn(cx);
        let moved = self.moved(cx);
        if let Some(name) = &moved {
            self.make_room(name, window, cx);
        }
        self.arrange(window, cx);
        self.save_soon(cx);
        if let Some(slot) = moved.and_then(|name| self.slots.get(&name)) {
            slot.focus_handle(cx).focus(window, cx);
        }
    }

    /// Returns the tabs in which each panel is.
    fn find_homes(&self, cx: &App) -> Vec<(PanelId, NodeId)> {
        let mut homes = Vec::new();
        for side in Side::ALL {
            if let Some(tree) = self.area.read(cx).layout(side.placement()) {
                tree.root().walk(&mut |node| {
                    if let PaneRef::Tabs { panels, .. } = node.kind() {
                        homes.extend(panels.iter().map(|panel| (*panel, node.id())));
                    }
                });
            }
        }
        homes
    }

    /// Returns the panel that a person dropped in other tabs since the last time.
    fn moved(&self, cx: &App) -> Option<SharedString> {
        let now = self.find_homes(cx);
        let moved = now.into_iter().find(|home| !self.homes.contains(home));
        let slot = self.slots.find(moved?.0)?;
        Some(slot.read(cx).name())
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

    /// Returns the size of a side, or of the middle, when it is open.
    pub(super) fn extent(&self, side: Side) -> Option<Size<Pixels>> {
        self.extent_with(side, self.applied)
    }

    /// Returns what a side would have with what the person wants now.
    pub(super) fn would_be(
        &self,
        side: Side,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Size<Pixels>> {
        let (room, _) = self.room(window, cx);
        let fitted = fit(&self.open_sides(cx), room);
        extent(side, fitted, self.bottom_place, room.size)
    }

    pub(super) fn extent_with(&self, side: Side, applied: Option<Fitted>) -> Option<Size<Pixels>> {
        extent(side, applied?, self.bottom_place, self.room?.size)
    }

    /// Returns the sides that the person wants, without those that have nothing to show.
    fn open_sides(&self, cx: &App) -> Sides {
        let mut sides = self.sides;
        for side in Side::ALL {
            if !self.has_panels(side, cx)
                && let Some(wanted) = sides.get_mut(side)
            {
                wanted.is_open = false;
            }
        }
        sides
    }

    /// Returns what the panels share, and whether that is beside the bars at the sides.
    fn room(&self, window: &Window, cx: &Context<Self>) -> (Room, bool) {
        let size = inside(window.viewport_size(), window_paddings(window));
        let height = (size.height - bars::height(cx)).max(Pixels::ZERO);
        let size = Size { height, ..size };
        let count = |side| self.panels_at(side, cx).len();
        // The place stands over the panels of the bottom.
        let count = (count(Side::Bottom) + 1).max(count(Side::Right));
        let has_bars = bars::sides::fit(size, count, cx);
        let bars = if has_bars {
            bars::sides::width(cx) * 2.
        } else {
            Pixels::ZERO
        };
        let room = Room {
            size: Size {
                width: (size.width - bars).max(Pixels::ZERO),
                height,
            },
            scale: scale(cx),
        };
        (room, has_bars)
    }

    /// Shows what there is room for.
    pub(super) fn arrange(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (room, has_bars) = self.room(window, cx);
        if self.has_bars != has_bars {
            self.has_bars = has_bars;
            // The button at the top takes over from the icon that had the focus, and the other way round.
            if self.icons.values().any(|icon| icon.is_focused(window)) {
                self.bar.focus(window, cx);
            }
        }
        let fitted = fit(&self.open_sides(cx), room);
        let span = self.bottom_place.span();
        self.area.update(cx, |area, cx| {
            area.set_bottom_dock_span(span, cx);
            area.set_center_min_size(room.middle(), cx);
            for side in Side::ALL {
                apply(area, side, fitted.get(side), window, cx);
            }
            // The tabs that a person can take away depend on what is hidden.
            cx.notify();
        });
        self.applied = Some(fitted);
        self.room = Some(room);
        self.fit_splits(window, cx);
        self.homes = self.find_homes(cx);
        self.is_filled = self.is_filling(cx);
        self.slots.forget_closed(self.area.read(cx), cx);
        let groups = self.groups(cx);
        for slot in self.slots.all() {
            let abilities = self.abilities(&slot.read(cx).name(), cx);
            let is_seen = groups.iter().any(|group| group.front == slot);
            slot.update(cx, |slot, cx| {
                slot.set_abilities(abilities, cx);
                slot.set_seen(is_seen, window, cx);
            });
        }
        self.keep_focus(window, cx);
        self.mark(window, cx);
        cx.notify();
    }

    /// Gives the focus to another panel when the one that has it is not on the screen any more.
    fn keep_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let slots = self.slots.all();
        let had = slots
            .into_iter()
            .find(|slot| slot.read(cx).has_focus(window, cx));
        if had.is_none_or(|slot| self.is_on_screen(&slot.read(cx).name(), cx)) {
            return;
        }
        let mut fronts: Vec<_> = self.groups(cx).into_iter().map(|it| it.front).collect();
        // The middle is where a person works most.
        fronts.sort_by_key(|slot| {
            let side = self.side_of(&slot.read(cx).name(), cx);
            side != Some(Side::Middle)
        });
        let next = fronts.first().map(|slot| slot.focus_handle(cx));
        next.unwrap_or_else(|| self.start.focus.clone())
            .focus(window, cx);
    }
}

fn extent(
    side: Side,
    applied: Fitted,
    place: BottomPlace,
    room: Size<Pixels>,
) -> Option<Size<Pixels>> {
    let width = |side| applied.get(side).unwrap_or_default();
    let middle = room.width - width(Side::Left) - width(Side::Right);
    let above = |side| {
        let bottom = applied.bottom.filter(|_| place.is_below(side));
        room.height - bottom.unwrap_or_default()
    };
    Some(match side {
        Side::Left | Side::Right => Size {
            width: applied.get(side)?,
            height: above(side),
        },
        Side::Bottom => {
            let sides = [Side::Left, Side::Right].into_iter();
            let below = sides.filter(|side| place.is_below(*side)).map(width);
            Size {
                width: below.fold(middle, |all, side| all + side),
                height: applied.bottom?,
            }
        }
        Side::Middle => Size {
            width: middle,
            height: above(side),
        },
    })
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
