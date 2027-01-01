// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The look of the panels. GPUI Kit draws nearly all of it.
//!
//! We add two things: our own views instead of the message about a panel that the app does not
//! have, and what stands over a panel, in `heads.rs`.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::dock::{
    BasePanelView, DockAreaRenderer, DockContext, DockPlacement, DockSkin, DropIndicator, NodeId,
    PanelState, TabGroupContext, TabGroupRenderer,
};
use gpui_kit::{AnyElement, AnyView, App, Axis, Div, Empty, IntoElement, Pixels, Stateful, Window};

use super::Slots;
use super::heads::head;

/// The look of a [`DockArea`](gpui_kit::component::dock::DockArea) in our windows.
pub(super) struct Skin {
    pub(super) kit: Rc<DockSkin>,
    pub(super) slots: Slots,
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
        match placement {
            // The bar at the left opens it again, so nothing of it stays.
            DockPlacement::Bottom => Pixels::ZERO,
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
        head(group, &slot, &self.slots, window, cx)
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
