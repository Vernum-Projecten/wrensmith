// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The look of the panels. GPUI Kit draws nearly all of it.
//!
//! We add four things: our own views instead of the message about a panel that the app does
//! not have, commands that work while a tab has the focus, dragging the only panel of a side,
//! and a closed bottom that is as high as its tabs at every text size.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::dock::{
    BasePanelView, DockAreaRenderer, DockContext, DockPlacement, DockSkin, DragPanel,
    DropIndicator, NodeId, PanelHandle, PanelState, TabGroupContext, TabGroupRenderer,
};
use gpui_kit::component::tab::{Tab, TabBar, TabVariant};
use gpui_kit::component::{ActiveTheme, Selectable, h_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext, Axis, Context, Div, Empty, InteractiveElement,
    IntoElement, ParentElement, Pixels, Rems, Render, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, rems,
};

use super::Slots;
use crate::layouts::shape;
use crate::theme::{self, TextSizes};

/// The room for the buttons at the end of the tabs, in root sizes.
const BUTTONS: f32 = 4.;

/// The room before the first tab when a line says which one is open.
const EDGE: Rems = Rems(0.5);

/// The look of a [`DockArea`](gpui_kit::component::dock::DockArea) in our windows.
pub(super) struct Skin {
    pub(super) kit: Rc<DockSkin>,
    pub(super) slots: Slots,
    /// The height of the tabs of the closed bottom, which the window sets.
    pub(super) strip: Rc<Cell<Pixels>>,
}

impl DockAreaRenderer for Skin {
    fn frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.kit.frame(window, cx)
    }

    fn split_frame(
        &self,
        node: NodeId,
        axis: Axis,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.kit.split_frame(node, axis, window, cx)
    }

    fn center_frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.kit.center_frame(window, cx)
    }

    fn render_split_handle(
        &self,
        handle: &gpui_kit::base::ResizeHandleContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.kit.render_split_handle(handle, window, cx)
    }

    fn closed_dock_extent(&self, placement: DockPlacement) -> Pixels {
        // GPUI Kit has one height for every text size, and does not ask for the size here.
        match placement {
            DockPlacement::Bottom => self.strip.get(),
            _ => self.kit.closed_dock_extent(placement),
        }
    }

    fn render_dock(
        &self,
        dock: &DockContext,
        content: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.kit.render_dock(dock, content, window, cx)
    }

    /// Every panel comes through here, because we do not name them to GPUI Kit. A panel that
    /// the window had before keeps its view.
    fn build_placeholder(
        &self,
        state: &PanelState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<dyn BasePanelView>> {
        Some(self.slots.build(state, window, cx))
    }

    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(Tabs {
            kit: self.kit.tab_group_renderer(),
            slots: self.slots.clone(),
        })
    }
}

struct Tabs {
    kit: Rc<dyn TabGroupRenderer>,
    slots: Slots,
}

impl TabGroupRenderer for Tabs {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.kit.frame(group, window, cx)
    }

    fn content_frame(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.kit.content_frame(group, window, cx)
    }

    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let shown = group.active_panel();
        let slot = shown.and_then(|panel| self.slots.find(panel.panel_id(cx)));
        let Some(slot) = slot else {
            return Empty.into_any_element();
        };
        let tabs = if group.is_zoomed() {
            filled(group, window, cx)
        } else {
            let tabs = self.kit.render_tab_bar(group, window, cx);
            only_tab(group, tabs, cx)
        };
        let tabs = if theme::tab_variant(cx) == TabVariant::Underline {
            away_from_the_edge(tabs, cx)
        } else {
            tabs
        };
        let slot = slot.read(cx);
        // The focus can be on a tab, and then a command means the panel in front.
        slot.handle(div().id("tabs"))
            .track_focus(slot.tabs())
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(tabs)
            .into_any_element()
    }

    fn render_active_panel(
        &self,
        panel: AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.kit.render_active_panel(panel, group, window, cx)
    }

    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.kit.render_drop_indicator(indicator, window, cx)
    }

    fn render_empty(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.kit.render_empty(group, window, cx)
    }
}

/// Gives tabs with a line the room at the start that the others have inside of them.
fn away_from_the_edge(tabs: AnyElement, cx: &App) -> AnyElement {
    let line = div()
        .absolute()
        .bottom_0()
        .inset_s(Pixels::ZERO, cx)
        .w(EDGE)
        .border_b_1()
        .border_color(cx.theme().border);
    div()
        .relative()
        .w_full()
        .ps(EDGE, cx)
        .child(tabs)
        .child(line)
        .into_any_element()
}

/// Lets a person drag the only tab of a side.
///
/// NOTE: gpui-base 1.2.0, `TabGroup::is_last_panel`: GPUI Kit does not let the last panel of a
/// side go. Ours can, because an empty side closes and the middle has a view for it.
fn only_tab(group: &TabGroupContext, tabs: AnyElement, cx: &App) -> AnyElement {
    let shown = group.active_panel();
    if group.is_draggable() || group.is_collapsed() {
        return tabs;
    }
    let front = shown.map(|panel| panel.panel_id(cx));
    let mut panels = group.panels().iter();
    let index = panels.position(|panel| Some(panel.panel_id(cx)) == front);
    let Some(drag) = index.and_then(|index| group.drag_panel(index, cx)) else {
        return tabs;
    };
    let title = shown.and_then(|panel| PanelHandle::of(panel).and_then(|it| it.tab_name(cx)));
    // The tab keeps the press of the mouse to itself, so this lies on top of it. It hides
    // nothing below it, and leaves the buttons at the end alone.
    let handle = div()
        .id("only-tab")
        .absolute()
        .top_0()
        .bottom_0()
        .inset_s(Pixels::ZERO, cx)
        .inset_e(rems(BUTTONS), cx)
        .on_drag(drag, move |drag: &DragPanel, offset, _, cx| {
            cx.stop_propagation();
            drag.set_drag_offset(offset);
            cx.new(|_| Dragged(title.clone().unwrap_or_default()))
        });
    div()
        .relative()
        .flex()
        .flex_col()
        .child(tabs)
        .child(handle)
        .into_any_element()
}

/// Draws the tabs of a group that fills the window.
///
/// The bar of GPUI Kit then always has a button with a name of its own beside ours. Nothing can
/// be dragged or dropped here, so tabs and our buttons are all that it needs.
fn filled(group: &TabGroupContext, window: &mut Window, cx: &mut App) -> AnyElement {
    let front = group.active_panel().map(|panel| panel.panel_id(cx));
    let shown = group.active_panel().and_then(PanelHandle::of);
    let buttons = shown.and_then(|panel| panel.title_suffix(window, cx));
    let panels = group.panels().iter().enumerate();
    let tabs: Vec<_> = panels
        .filter(|(_, panel)| panel.visible(cx))
        .map(|(index, panel)| {
            let name = PanelHandle::of(panel).and_then(|it| it.tab_name(cx));
            let group = group.clone();
            Tab::new()
                .label(name.unwrap_or_default())
                .selected(Some(panel.panel_id(cx)) == front)
                .on_click(move |_, window, cx| group.select_tab(index, window, cx))
        })
        .collect();
    TabBar::new("tab-bar")
        .with_variant(theme::tab_variant(cx))
        .children(tabs)
        .suffix(
            h_flex()
                .h_full()
                .px_2()
                .border_b_1()
                .border_s(shape::pixels(1.), cx)
                .border_color(cx.theme().border)
                .bg(cx.theme().tab_bar)
                .children(buttons),
        )
        .into_any_element()
}

/// What the pointer carries. GPUI Kit has such a view and does not let others make it.
struct Dragged(SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .py_1()
            .px_3()
            .font_family(cx.theme().font_family.clone())
            .text_normal()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .bg(cx.theme().tab_active)
            .text_color(cx.theme().tab_active_foreground)
            .child(self.0.clone())
    }
}
