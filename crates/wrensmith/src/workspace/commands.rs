// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person can do with panels and layouts, by keyboard, menu and palette.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, App, Axis, Context, Entity, FocusHandle, Focusable, InteractiveElement, SharedString,
    Window,
};
use wrensmith_project::layout::NamedLayout;

use super::Workspace;
use super::arrange::scale;
use super::slot::Slot;
use super::slots::id;
use super::tree::focused;
use crate::bars::sides::{ShowNames, turn_names};
use crate::language::Text;
use crate::layouts::shape::{self, Arrangement};
use crate::layouts::{self, Delete, Reset, Save, Use};
use crate::menus::{self, Off, State};
use crate::panels::documents::{self, Close, Open, Replace};
use crate::panels::{
    BelowEverything, BelowLeftAndMiddle, BelowMiddle, BottomPlace, FillWindow, FocusNext,
    FocusPrevious, Side, Toggle, ToggleBottom, ToggleLeftSide, ToggleRightSide,
};
use crate::theme::scaled;

/// How far one press of a key moves an edge, at a text size of 100%.
const STEP: f32 = 32.;

impl Workspace {
    /// Shows a panel and goes to it, or hides it when the person sees it.
    pub(crate) fn toggle(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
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
        self.make_room(name, window, cx);
        self.changed(window, cx);
        go_to(&slot.focus_handle(cx), window, cx);
    }

    /// Goes to a tab, and opens the one of a file when it is not there.
    fn open_tab(&mut self, tab: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.learn(cx);
        if self.slots.get(tab).is_none() {
            let state = shape::panel(tab, true);
            let panel = self.slots.build(&state, window, cx);
            self.area.update(cx, |area, cx| {
                area.add_panel_view(panel, Side::Middle.placement(), None, window, cx);
            });
        }
        self.bring(tab, window, cx);
        self.uncover_panel_about(tab, window, cx);
    }

    /// Brings the panel about a file before the others in its group. It opens nothing that the person closed, and
    /// covers no file.
    fn uncover_panel_about(&self, tab: &str, window: &mut Window, cx: &mut Context<Self>) {
        let panel = documents::panel_about(tab);
        let Some((name, group)) = panel.and_then(|name| Some((name, self.group_of(name, cx)?)))
        else {
            return;
        };
        let covers = group.panels.iter().any(|slot| slot.read(cx).is_document());
        if let Some(slot) = self.slots.get(name).filter(|_| !covers) {
            self.area
                .update(cx, |area, cx| area.select_panel(id(&slot), window, cx));
        }
    }

    /// Hides a panel, which keeps its place. At the bottom and the right its side closes with it, so that the view gets
    /// the room and no other panel comes in its place. A side with a file stays open.
    pub(super) fn hide(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_filling(cx) {
            self.area
                .update(cx, |area, cx| area.set_zoomed_out(window, cx));
            self.changed(window, cx);
        }
        let side = self.side_of(name, cx);
        if let Some(side @ (Side::Bottom | Side::Right)) = side
            && self.is_on_screen(name, cx)
            && !self.has_document(side, cx)
        {
            let groups = self.groups(cx).into_iter();
            let here = groups.filter(|group| {
                let front = group.front.read(cx).name();
                self.side_of(&front, cx) == Some(side)
            });
            // A person can have put several beside each other, and then the others stay.
            if here.count() == 1 {
                let Some(slot) = self.slots.get(name) else {
                    return;
                };
                let had_focus = slot.read(cx).has_focus(window, cx);
                self.toggle_side(side, window, cx);
                let next = self.middle_focus(cx);
                Self::hand_over(&slot, next, had_focus, window, cx);
                return;
            }
        }
        // The file comes forward. Without one there are no tabs, and nobody expects another panel in this place.
        let group = self.group_of(name, cx);
        let panels = group.map_or_else(Vec::new, |group| group.panels);
        if let Some(file) = panels.iter().find(|slot| slot.read(cx).is_document()) {
            self.area
                .update(cx, |area, cx| area.select_panel(id(file), window, cx));
        } else if matches!(side, Some(Side::Bottom | Side::Right)) {
            for slot in panels {
                if slot.read(cx).name() != name {
                    slot.update(cx, |slot, cx| slot.show(false, window, cx));
                }
            }
        }
        self.leave(name, window, cx, |_, slot, window, cx| {
            slot.update(cx, |slot, cx| slot.show(false, window, cx));
        });
    }

    /// Closes the tab of a file, after a question when it has unsaved work.
    pub(super) fn close(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let slot = self.slots.get(name);
        let Some(ask) = slot.and_then(|slot| slot.read(cx).before_close()) else {
            self.close_now(name, window, cx);
            return;
        };
        let (this, name) = (cx.weak_entity(), name.to_owned());
        let then = move |window: &mut Window, cx: &mut App| {
            // Fails when the window is closing.
            drop(this.update(cx, |this, cx| this.close_now(&name, window, cx)));
        };
        // The question looks at the windows, and this one is busy until then.
        window.defer(cx, move |window, cx| ask(Box::new(then), window, cx));
    }

    fn replace_tab(&mut self, replace: &Replace, window: &mut Window, cx: &mut Context<Self>) {
        if self.slots.get(&replace.tab).is_none() {
            return;
        }
        if let Some(by) = &replace.by {
            self.open_tab(by, window, cx);
        }
        self.close_now(&replace.tab, window, cx);
    }

    fn close_now(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(name, window, cx, |this, slot, window, cx| {
            let slot = slot.clone();
            this.area
                .update(cx, |area, cx| area.remove_panel(slot, window, cx));
        });
    }

    /// Takes a panel off the screen. The focus goes to the one that takes its place, or else to
    /// another one.
    fn leave(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        go: impl FnOnce(&Self, &Entity<Slot>, &mut Window, &mut Context<Self>),
    ) {
        let Some(slot) = self.slots.get(name) else {
            return;
        };
        self.learn(cx);
        let had_focus = slot.read(cx).has_focus(window, cx);
        let beside = self.group_of(name, cx).and_then(|group| {
            let mut others = group.panels.into_iter();
            others.find(|other| *other != slot)
        });
        go(self, &slot, window, cx);
        if beside.is_none() {
            // Nothing is left in the group, so it cannot fill the window.
            self.area
                .update(cx, |area, cx| area.set_zoomed_out(window, cx));
        }
        self.changed(window, cx);
        // The person sees the one in front now.
        let beside = beside.map(|slot| {
            let group = self.group_of(&slot.read(cx).name(), cx);
            group.map_or(slot, |group| group.front)
        });
        let first = || self.groups(cx).into_iter().next().map(|group| group.front);
        let next = beside.or_else(first).map(|next| next.focus_handle(cx));
        let next = next.unwrap_or_else(|| self.start.focus.clone());
        Self::hand_over(&slot, next, had_focus, window, cx);
    }

    /// Gives the focus of a panel that is gone to another one.
    fn hand_over(
        slot: &Entity<Slot>,
        next: FocusHandle,
        had_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if had_focus {
            next.focus(window, cx);
        }
        // An open menu has the focus now, and gives it back to the panel that is gone.
        let own = slot.focus_handle(cx);
        menus::after_menu(window, cx, move |window, cx| {
            let focused = window.focused(cx);
            let is_there = focused.is_some_and(|focused| focused.is_rendered(window));
            if !is_there || own.contains_focused(window, cx) {
                next.focus(window, cx);
            }
        });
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

    fn put_bottom(&mut self, place: BottomPlace, window: &mut Window, cx: &mut Context<Self>) {
        self.learn(cx);
        self.bottom_place = place;
        // One panel over the whole window would hide what changed.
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
        let mut now = focused(&groups, window, cx);
        let fronts = groups.iter().map(|group| group.front.focus_handle(cx));
        let mut stops: Vec<_> = fronts.collect();
        if self.shows_start(cx) {
            // It stands where the middle is in the order of the sides.
            let at = usize::from(self.applied.is_some_and(|applied| applied.left.is_some()));
            let start = self.start.focus.clone();
            now = if start.contains_focused(window, cx) {
                Some(at)
            } else {
                now.map(|now| now + usize::from(now >= at))
            };
            stops.insert(at.min(stops.len()), start);
        }
        // The bar at the left stands before all of them, and the one at the right after them.
        stops.insert(0, self.bar.clone());
        now = now.map(|now| now + 1);
        let here = |panel: &str| self.side_of(panel, cx) == Some(Side::Right);
        let mut icons = self.icons.iter();
        let icon = icons.find(|(_, focus)| focus.is_focused(window));
        if self.bar.is_focused(window) || icon.is_some_and(|(panel, _)| !here(panel)) {
            now = Some(0);
        } else if icon.is_some() {
            now = Some(stops.len());
        }
        let mut kinds = self.slots.kinds().iter();
        let first = kinds.find(|kind| self.has_bars && here(kind.name()));
        stops.extend(first.and_then(|kind| self.icons.get(kind.name()).cloned()));
        if let Some(next) = step(now, stops.len(), forward).and_then(|at| stops.get(at)) {
            next.focus(window, cx);
        }
    }

    /// Goes to the middle, which is where a person works in the place. It changes nothing when they work there
    /// already.
    pub(crate) fn work_in_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.works_in(window, cx).is_none() {
            return;
        }
        self.area
            .update(cx, |area, cx| area.set_zoomed_out(window, cx));
        self.changed(window, cx);
        go_to(&self.middle_focus(cx), window, cx);
    }

    /// Returns the focus of what the middle shows.
    fn middle_focus(&self, cx: &App) -> FocusHandle {
        let mut groups = self.groups(cx).into_iter();
        let middle = groups.find(|group| {
            let name = group.front.read(cx).name();
            self.side_of(&name, cx) == Some(Side::Middle)
        });
        let focus = middle.map(|group| group.front.focus_handle(cx));
        focus.unwrap_or_else(|| self.start.focus.clone())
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
            let parts = self.splits.get(&split.node);
            let step = scaled(step, cx);
            if let Some(sizes) = parts.and_then(|it| it.divide(split.own, split.other, step)) {
                self.area.update(cx, |area, cx| {
                    area.set_split_sizes(split.node, sizes, window, cx);
                });
                self.changed(window, cx);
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
        // A layout has no files of a project, so the open ones stay.
        let mut open = self.slots.documents(cx).into_iter();
        let front = open.find(|name| self.is_on_screen(name, cx));
        self.load(state, window, cx);
        if let Some(slot) = front.and_then(|name| self.slots.get(&name)) {
            self.area
                .update(cx, |area, cx| area.select_panel(id(&slot), window, cx));
            self.arrange(window, cx);
        }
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
        let mut state = self.state(cx);
        state.panels = shape::without_documents(state.panels);
        if let Some(panels) = layouts::write(&state) {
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

    /// Returns every panel with its name, and whether the person sees it now.
    pub(crate) fn panels(&self, cx: &App) -> Vec<(Toggle, SharedString, bool)> {
        let kinds = self.slots.kinds().iter();
        let panels = kinds.map(|kind| {
            let toggle = Toggle {
                panel: kind.name().into(),
            };
            (
                toggle,
                kind.title().into(),
                self.is_on_screen(kind.name(), cx),
            )
        });
        panels.collect()
    }

    /// Returns how a menu shows a side: checked when it is open, and off when it is empty.
    pub(crate) fn side_state(&self, side: Side, cx: &App) -> State {
        let has_panels = self.has_panels(side, cx);
        State {
            checked: has_panels && self.is_open(side, cx),
            off: (!has_panels).then_some(Off::LeftOut),
        }
    }

    /// Returns why a command can do nothing now in this window, when nobody can guess it.
    pub(crate) fn why_not(&self, action: &dyn Action, cx: &App) -> Option<Text> {
        if action.partial_eq(&Delete) {
            let is_ours = self.name.is_none();
            return is_ours.then(|| Text::new("layout.delete.which"));
        }
        let mut sides = Side::ALL.into_iter();
        let side = sides.find(|side| {
            let toggle = side.toggle();
            toggle.is_some_and(|toggle| toggle.partial_eq(action))
        })?;
        (!self.has_panels(side, cx)).then(|| Text::new("menu.view.no_panel_there"))
    }

    /// Lets the menus say which panels and sides this window shows.
    pub(super) fn mark(&self, window: &Window, cx: &mut Context<Self>) {
        if !window.is_window_active() {
            return;
        }
        let mut marks: Vec<(Box<dyn Action>, State)> = Vec::new();
        for (toggle, _, checked) in self.panels(cx) {
            marks.push((Box::new(toggle), State { checked, off: None }));
        }
        for side in Side::ALL {
            let state = self.side_state(side, cx);
            marks.extend(side.toggle().map(|action| (action, state)));
        }
        for place in BottomPlace::ALL {
            let checked = place == self.bottom_place;
            marks.push((place.action(), State { checked, off: None }));
        }
        let without_name = State {
            checked: false,
            off: self.name.is_none().then_some(Off::LeftOut),
        };
        marks.push((Box::new(Delete), without_name));
        let fills = State {
            checked: self.is_filled,
            off: None,
        };
        marks.push((Box::new(FillWindow), fills));
        menus::mark(marks, cx);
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
    let below_left = on(|this, window, cx| {
        this.put_bottom(BottomPlace::LeftAndMiddle, window, cx);
    });
    let below_middle = on(|this, window, cx| this.put_bottom(BottomPlace::Middle, window, cx));
    let below_all = on(|this, window, cx| this.put_bottom(BottomPlace::Everything, window, cx));
    let reset = on(Workspace::reset);
    let element = element
        .on_action({
            let workspace = workspace.clone();
            move |toggle: &Toggle, window, cx| {
                workspace.update(cx, |it, cx| it.toggle(&toggle.panel, window, cx));
            }
        })
        .on_action({
            let workspace = workspace.clone();
            move |open: &Open, window, cx| {
                workspace.update(cx, |it, cx| it.open_tab(&open.tab, window, cx));
            }
        })
        .on_action({
            let workspace = workspace.clone();
            move |close: &Close, window, cx| {
                workspace.update(cx, |it, cx| it.close(&close.tab, window, cx));
            }
        })
        .on_action({
            let workspace = workspace.clone();
            move |replace: &Replace, window, cx| {
                workspace.update(cx, |it, cx| it.replace_tab(replace, window, cx));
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
        .on_action(move |_: &BelowLeftAndMiddle, window, cx| below_left(window, cx))
        .on_action(move |_: &BelowMiddle, window, cx| below_middle(window, cx))
        .on_action(move |_: &BelowEverything, window, cx| below_all(window, cx))
        .on_action(move |_: &FocusNext, window, cx| next(window, cx))
        .on_action(move |_: &FocusPrevious, window, cx| previous(window, cx))
        .on_action(move |_: &Reset, window, cx| reset(window, cx))
        .on_action(|_: &ShowNames, _, cx| turn_names(cx))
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
                menus::close_open(window, cx, move |window, cx| {
                    layouts::ask_name(now.as_deref(), window, cx, move |name, window, cx| {
                        workspace.update(cx, |it, cx| it.save_as(name, window, cx));
                    });
                });
            }
        });
    let Some(name) = this.name.clone() else {
        return element;
    };
    let workspace = workspace.clone();
    element.on_action(move |_: &Delete, window, cx| {
        let (workspace, name) = (workspace.clone(), name.clone());
        menus::close_open(window, cx, move |window, cx| {
            layouts::ask_to_delete(&name.clone(), window, cx, move |window, cx| {
                layouts::remove_named(&name, cx);
                workspace.update(cx, |it, cx| it.mark(window, cx));
            });
        });
    })
}

/// Gives the focus to a part, also when the command comes from an open menu.
fn go_to(focus: &FocusHandle, window: &mut Window, cx: &mut App) {
    focus.focus(window, cx);
    // The menu gives the focus back to where it was, and that part can be gone.
    let focus = focus.clone();
    menus::after_menu(window, cx, move |window, cx| focus.focus(window, cx));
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

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn going_on_from_the_last_one_starts_again() {
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(2), 3, true), Some(0));
        assert_eq!(step(Some(0), 3, false), Some(2));
        assert_eq!(step(Some(1), 3, true), Some(2));
    }
}
