// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person can do with panels and layouts, by keyboard, menu and palette.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, App, Axis, Context, Entity, Focusable, InteractiveElement, Pixels, SharedString, Window,
};
use wrensmith_project::layout::NamedLayout;

use super::Workspace;
use super::arrange::scale;
use super::slots::id;
use super::tree::{focused, sizes};
use crate::layouts::shape::Arrangement;
use crate::layouts::{self, Delete, Reset, Save, Use, shape};
use crate::menus::{self, Menus, State};
use crate::panels::{
    FocusNext, FocusPrevious, Side, Toggle, ToggleBottom, ToggleLeftSide, ToggleRightSide,
};
use crate::theme::scaled;

/// How far one press of a key moves an edge, at a text size of 100%.
const STEP: f32 = 32.;

/// A part of a split never gets smaller than this, because GPUI Kit does not allow it.
const LEAST: f32 = 100.;

impl Workspace {
    /// Shows a panel and goes to it, or hides it when the person sees it.
    fn toggle(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_on_screen(name, cx) {
            self.hide(name, window, cx);
        } else {
            self.show(name, window, cx);
        }
    }

    /// Brings a panel to the front, opens its side, and gives it the focus.
    pub(crate) fn show(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.learn(cx);
        self.bring(name, window, cx);
    }

    fn bring(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(slot), Some(side)) = (self.slots.get(name), self.side_of(name, cx)) else {
            return;
        };
        slot.update(cx, |slot, cx| slot.show(true, window, cx));
        self.open(side);
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            area.select_panel(id(&slot), window, cx);
        });
        self.changed(window, cx);
        slot.focus_handle(cx).focus(window, cx);
    }

    /// Hides a panel. The focus goes to the panel that takes its place, or else to another one.
    pub(super) fn hide(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slot) = self.slots.get(name) else {
            return;
        };
        self.learn(cx);
        let had_focus = slot.focus_handle(cx).contains_focused(window, cx);
        let beside = self.group_of(name, cx).and_then(|group| {
            let mut others = group.panels.into_iter();
            others.find(|other| *other != slot)
        });
        slot.update(cx, |slot, cx| slot.show(false, window, cx));
        if beside.is_none() {
            // Nothing is left in the group, so it cannot fill the window.
            self.area
                .update(cx, |area, cx| area.set_zoomed_out(window, cx));
        }
        self.changed(window, cx);
        if had_focus {
            let first = || self.groups(cx).into_iter().next().map(|group| group.front);
            if let Some(next) = beside.or_else(first) {
                next.focus_handle(cx).focus(window, cx);
            }
        }
    }

    fn open(&mut self, side: Side) {
        if let Some(wanted) = self.sides.get_mut(side) {
            wanted.is_open = true;
        }
        self.sides.prefer(side);
    }

    fn toggle_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.learn(cx);
        if self.is_open(side, cx) {
            if let Some(wanted) = self.sides.get_mut(side) {
                wanted.is_open = false;
            }
        } else {
            self.open(side);
        }
        self.area
            .update(cx, |area, cx| area.set_zoomed_out(window, cx));
        self.changed(window, cx);
    }

    /// Moves a panel to another side and goes there with it.
    pub(super) fn move_to(
        &mut self,
        name: &str,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(slot) = self.slots.get(name) else {
            return;
        };
        let panel = self.area.read(cx).panel(id(&slot)).cloned();
        let Some(panel) = panel else {
            return;
        };
        self.learn(cx);
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            area.add_panel_view(panel, side.placement(), None, window, cx);
        });
        self.bring(name, window, cx);
    }

    /// Lets a panel fill the window, or puts it back.
    pub(super) fn fill(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let node = self.node_of(name, cx);
        self.area.update(cx, |area, cx| match node {
            Some(node) if !area.is_zoomed() => area.set_zoomed_in(node, window, cx),
            _ => area.set_zoomed_out(window, cx),
        });
        self.changed(window, cx);
    }

    /// Shows the next tab beside a panel, or the one before it.
    pub(super) fn turn(
        &mut self,
        name: &str,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(group) = self.group_of(name, cx) else {
            return;
        };
        let now = group.panels.iter().position(|slot| *slot == group.front);
        if let Some(next) =
            step(now, group.panels.len(), forward).and_then(|at| group.panels.get(at))
        {
            self.area
                .update(cx, |area, cx| area.select_panel(id(next), window, cx));
            next.focus_handle(cx).focus(window, cx);
        }
    }

    /// Goes to the next panel on the screen, or to the one before it.
    fn go(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let groups = self.groups(cx);
        let now = focused(&groups, window, cx);
        if let Some(group) = step(now, groups.len(), forward).and_then(|at| groups.get(at)) {
            group.front.focus_handle(cx).focus(window, cx);
        }
    }

    /// Moves the edge of a panel by one step.
    pub(super) fn resize(
        &mut self,
        name: &str,
        axis: Axis,
        grows: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.learn(cx);
        let step = if grows { STEP } else { -STEP };
        if let Some(split) = self.split_around(name, axis, cx) {
            // The tree has no sizes until someone moves an edge, and the layout always has them.
            let state = self.area.read(cx).dump(cx);
            let side = self.side_of(name, cx);
            let measured = side.and_then(|side| sizes(self, side, split.node, &state, cx));
            let sizes = measured.unwrap_or(split.sizes);
            if let Some(sizes) = divide(sizes, split.own, split.other, scaled(step, cx)) {
                self.area.update(cx, |area, cx| {
                    area.set_split_sizes(split.node, sizes, window, cx);
                });
            }
            return;
        }
        let Some(side) = self.side_of(name, cx) else {
            return;
        };
        // From what the person sees, because the window can be too small for what they want.
        let now = self.applied.and_then(|applied| applied.get(side));
        let scale = scale(cx);
        if let (Some(now), Some(wanted)) = (now, self.sides.get_mut(side)) {
            wanted.size = (now + scaled(step, cx)) / scale;
        }
        self.changed(window, cx);
        // Beyond its limits the edge stands still, and so does what we remember.
        let now = self.applied.and_then(|applied| applied.get(side));
        if let (Some(now), Some(wanted)) = (now, self.sides.get_mut(side)) {
            wanted.size = now / scale;
        }
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.arrange(window, cx);
        self.save_soon(cx);
    }

    /// Uses another layout from now on.
    fn use_layout(
        &mut self,
        name: Option<SharedString>,
        state: Arrangement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.name = name;
        self.load(state, window, cx);
        self.save_soon(cx);
    }

    /// Puts every panel where the app has it.
    pub(crate) fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.use_layout(None, Arrangement::default(), window, cx);
    }

    fn use_named(&mut self, name: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        // Another window can have deleted it a moment ago.
        if let Some(state) = layouts::named(name, cx) {
            self.use_layout(Some(name.clone()), state, window, cx);
        }
    }

    pub(super) fn save_as(&mut self, name: SharedString, window: &Window, cx: &mut Context<Self>) {
        self.learn(cx);
        if let Some(panels) = layouts::write(&self.state(cx)) {
            let layout = NamedLayout {
                name: name.to_string(),
                panels,
            };
            self.name = Some(name);
            layouts::save_named(layout, cx);
            self.mark(window, cx);
            self.save_soon(cx);
            cx.notify();
        }
    }

    /// Lets go of the name of a layout that was deleted. The panels stay where they are.
    pub(crate) fn forget(&mut self, name: &SharedString, cx: &mut Context<Self>) {
        if self.name.as_ref() == Some(name) {
            self.name = None;
            self.save_soon(cx);
            cx.notify();
        }
    }

    /// Returns how a menu shows a side: checked when it is open, and grey when it is empty.
    pub(crate) fn side_state(&self, side: Side, cx: &App) -> State {
        let has_panels = self.has_panels(side, cx);
        State {
            checked: has_panels && self.is_open(side, cx),
            disabled: !has_panels,
        }
    }

    /// Lets the menus say which panels and sides this window shows.
    pub(super) fn mark(&self, window: &Window, cx: &mut Context<Self>) {
        if !window.is_window_active() {
            return;
        }
        let mut marks: Vec<(Box<dyn Action>, State)> = Vec::new();
        for kind in self.slots.kinds() {
            let toggle = Toggle {
                panel: kind.name().into(),
            };
            let checked = self.is_on_screen(kind.name(), cx);
            marks.push((
                Box::new(toggle),
                State {
                    checked,
                    disabled: false,
                },
            ));
        }
        for side in Side::ALL {
            let state = self.side_state(side, cx);
            marks.extend(side.toggle().map(|action| (action, state)));
        }
        let without_name = State {
            checked: false,
            disabled: self.name.is_none(),
        };
        marks.push((Box::new(Delete), without_name));
        marks.retain(|(action, state)| {
            let menus = cx.global::<Menus>();
            menus
                .state(action.as_ref())
                .is_some_and(|now| now != *state)
        });
        if marks.is_empty() {
            return;
        }
        // Every menu is built again, so this waits until the window has its new form.
        cx.defer(move |cx| {
            menus::add(cx, |menus| {
                for (action, state) in marks {
                    menus.mark(action.as_ref(), state);
                }
            });
        });
    }
}

/// Lets the window run the commands of its panels, wherever the focus is.
///
/// A command that would do nothing has no handler, so that menus and the palette show it as
/// not available.
pub(crate) fn handle<E: InteractiveElement + FluentBuilder>(
    workspace: &Entity<Workspace>,
    element: E,
    cx: &App,
) -> E {
    let on = |act: fn(&mut Workspace, &mut Window, &mut Context<Workspace>)| {
        let workspace = workspace.clone();
        move |window: &mut Window, cx: &mut App| {
            workspace.update(cx, |workspace, cx| act(workspace, window, cx));
        }
    };
    let this = workspace.read(cx);
    let has = |side| this.has_panels(side, cx);
    let left = on(|this, window, cx| this.toggle_side(Side::Left, window, cx));
    let right = on(|this, window, cx| this.toggle_side(Side::Right, window, cx));
    let bottom = on(|this, window, cx| this.toggle_side(Side::Bottom, window, cx));
    let next = on(|this, window, cx| this.go(true, window, cx));
    let previous = on(|this, window, cx| this.go(false, window, cx));
    let reset = on(Workspace::reset);
    let element = element
        .on_action({
            let workspace = workspace.clone();
            move |toggle: &Toggle, window, cx| {
                workspace.update(cx, |it, cx| it.toggle(&toggle.panel, window, cx));
            }
        })
        .when(has(Side::Left), |this| {
            this.on_action(move |_: &ToggleLeftSide, window, cx| left(window, cx))
        })
        .when(has(Side::Right), |this| {
            this.on_action(move |_: &ToggleRightSide, window, cx| right(window, cx))
        })
        .when(has(Side::Bottom), |this| {
            this.on_action(move |_: &ToggleBottom, window, cx| bottom(window, cx))
        })
        .on_action(move |_: &FocusNext, window, cx| next(window, cx))
        .on_action(move |_: &FocusPrevious, window, cx| previous(window, cx))
        .on_action(move |_: &Reset, window, cx| reset(window, cx))
        .on_action({
            let workspace = workspace.clone();
            move |wanted: &Use, window, cx| {
                workspace.update(cx, |it, cx| it.use_named(&wanted.name, window, cx));
            }
        })
        .on_action({
            let workspace = workspace.clone();
            move |_: &Save, window, cx| {
                let now = workspace.read(cx).name.clone();
                let workspace = workspace.clone();
                layouts::ask_name(now.as_deref(), window, cx, move |name, window, cx| {
                    workspace.update(cx, |it, cx| it.save_as(name, window, cx));
                });
            }
        });
    let Some(name) = this.name.clone() else {
        return element;
    };
    let workspace = workspace.clone();
    element.on_action(move |_: &Delete, window, cx| {
        let (workspace, name) = (workspace.clone(), name.clone());
        layouts::ask_to_delete(&name.clone(), window, cx, move |window, cx| {
            layouts::remove_named(&name, cx);
            workspace.update(cx, |it, cx| it.mark(window, cx));
        });
    })
}

/// Returns the place after or before `now` in a ring, or its first or last place.
fn step(now: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match (now, forward) {
        (None, true) => 0,
        (Some(now), true) if now >= last => 0,
        (Some(now), true) => now + 1,
        (None | Some(0), false) => last,
        (Some(now), false) => now - 1,
    })
}

/// Moves room between two parts of a split. Nothing when there is none to move.
fn divide(mut sizes: Vec<Pixels>, own: usize, other: usize, step: Pixels) -> Option<Vec<Pixels>> {
    let least = shape::pixels(LEAST);
    let (now, beside) = (*sizes.get(own)?, *sizes.get(other)?);
    let step = if step > Pixels::ZERO {
        step.min((beside - least).max(Pixels::ZERO))
    } else {
        step.max((least - now).min(Pixels::ZERO))
    };
    *sizes.get_mut(own)? = now + step;
    *sizes.get_mut(other)? = beside - step;
    (step != Pixels::ZERO).then_some(sizes)
}

#[cfg(test)]
mod tests {
    use super::{divide, shape::pixels, step};

    #[test]
    fn going_on_from_the_last_one_starts_again() {
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(2), 3, true), Some(0));
        assert_eq!(step(Some(0), 3, false), Some(2));
        assert_eq!(step(Some(1), 3, true), Some(2));
    }

    #[test]
    fn a_part_takes_room_from_its_neighbour_until_that_is_small() {
        let sizes = |sizes: &[f32]| sizes.iter().copied().map(pixels).collect::<Vec<_>>();
        let start = sizes(&[200., 120., 300.]);
        let grown = divide(start.clone(), 0, 1, pixels(32.));
        assert_eq!(grown, Some(sizes(&[220., 100., 300.])));
        let smaller = divide(start.clone(), 0, 1, pixels(-32.));
        assert_eq!(smaller, Some(sizes(&[168., 152., 300.])));
        assert_eq!(divide(sizes(&[200., 100.]), 0, 1, pixels(32.)), None);
        assert_eq!(divide(start, 0, 7, pixels(32.)), None);
    }
}
