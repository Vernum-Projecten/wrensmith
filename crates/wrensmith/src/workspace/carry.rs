// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the window draws around its panels: the middle when it has none, and places to drop a
//! panel on a side that shows none.
//!
//! GPUI Kit takes a panel only where another one is. A side that is empty or closed has none, so
//! while a person carries a panel, the window makes room at that edge for a place to drop it.

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::dock::DragPanel;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, DragMoveEvent, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Window, div,
};

use super::Workspace;
use crate::panels::Side;
use crate::theme::scaled;

/// The width of such a place, at a text size of 100%.
const PLACE: f32 = 40.;

impl Workspace {
    /// Returns the place for one side, when a panel is carried and nothing else there takes it.
    fn place(&self, side: Side, cx: &Context<Self>) -> Option<AnyElement> {
        let is_open = self.applied.is_some_and(|it| it.get(side).is_some());
        if !self.drags || is_open {
            return None;
        }
        let depth = scaled(PLACE, cx);
        let place = div()
            .id(match side {
                Side::Left => "drop-left",
                Side::Right => "drop-right",
                Side::Bottom | Side::Middle => "drop-bottom",
            })
            .flex_shrink_0()
            .map(|this| match side {
                Side::Left | Side::Right => this.w(depth).h_full(),
                Side::Bottom | Side::Middle => this.h(depth).w_full(),
            })
            .border_1()
            .border_dashed()
            .border_color(cx.theme().drag_border)
            .bg(cx.theme().tab_bar)
            .drag_over::<DragPanel>(|this, _, _, cx| this.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |this, drag, window, cx| {
                this.take(drag, side, window, cx);
            }));
        Some(place.into_any_element())
    }
}

impl Workspace {
    /// Whether the middle has nothing else to show.
    pub(super) fn shows_start(&self, cx: &App) -> bool {
        !self.is_filled && !self.has_panels(Side::Middle, cx)
    }

    /// Draws the empty middle over the place that the dock keeps for it.
    fn middle(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let applied = self.applied.filter(|_| self.shows_start(cx))?;
        let middle = div()
            .id("empty-middle")
            .absolute()
            .top_0()
            .bottom(applied.bottom.unwrap_or(self.strip.get()))
            .inset_s(applied.left.unwrap_or_default(), cx)
            .inset_e(applied.right.unwrap_or_default(), cx)
            .child(self.start.view.clone())
            .child(
                div()
                    .id("drop-middle")
                    .absolute()
                    .inset_0()
                    .drag_over::<DragPanel>(|this, _, _, cx| this.bg(cx.theme().drop_target))
                    .on_drop(cx.listener(|this, drag, window, cx| {
                        this.take(drag, Side::Middle, window, cx);
                    })),
            );
        Some(middle.into_any_element())
    }

    /// Moves the panel that a person drops to a side.
    fn take(&mut self, drag: &DragPanel, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.drags = false;
        if let Some(slot) = self.slots.find(drag.panel()) {
            let name = slot.read(cx).name();
            self.move_to(&name, side, window, cx);
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // GPUI draws the window again when the person lets go anywhere.
        self.drags &= cx.has_active_drag();
        self.note_drawn(cx);
        v_flex()
            .size_full()
            .on_drag_move(cx.listener(|this, _: &DragMoveEvent<DragPanel>, _, cx| {
                if !this.drags && !this.is_filled {
                    this.drags = true;
                    cx.notify();
                }
            }))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(self.place(Side::Left, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.area.clone())
                            .children(self.middle(cx)),
                    )
                    .children(self.place(Side::Right, cx)),
            )
            .children(self.place(Side::Bottom, cx))
    }
}
