// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text above buttons that stay in place. When large text needs more room than there is, the
//! text scrolls with the mouse and the keyboard, and a bar shows that there is more.

use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::component::v_flex;
use gpui_kit::{
    AnyElement, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, ScrollHandle,
    StatefulInteractiveElement, Styled, TestSupportExt, div, point, rems,
};

/// The part of the visible text that one press of an arrow key moves.
const LINE: f32 = 0.2;
/// The same for a page key, which leaves a little of the old text.
const PAGE: f32 = 0.9;

/// Draws text that takes the room that is left, and scrolls inside it.
pub(crate) fn text(
    id: &'static str,
    scroll: &ScrollHandle,
    parts: impl IntoIterator<Item = AnyElement>,
) -> impl IntoElement {
    v_flex()
        .relative()
        .min_h_0()
        .w_full()
        .child(
            v_flex()
                .id(id)
                .test_support()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .gap_2()
                .children(parts),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                // In the space beside the text, so that it covers no letter.
                .right(rems(-0.75))
                .child(Scrollbar::vertical(scroll).mode(ScrollbarMode::Always)),
        )
}

/// Lets the arrow and page keys scroll the text while the focus is on a button beside it.
pub(crate) fn scrolls_with_keys<E: InteractiveElement>(element: E, scroll: &ScrollHandle) -> E {
    let scroll = scroll.clone();
    element.on_key_down(move |event: &KeyDownEvent, window, cx| {
        let pages = match event.keystroke.key.as_str() {
            "down" => LINE,
            "up" => -LINE,
            "pagedown" => PAGE,
            "pageup" => -PAGE,
            _ => return,
        };
        let (offset, most) = (scroll.offset(), scroll.max_offset().y);
        if event.keystroke.modifiers.modified() || most <= Pixels::ZERO {
            return;
        }
        let next = offset.y - scroll.bounds().size.height * pages;
        scroll.set_offset(point(offset.x, next.clamp(-most, Pixels::ZERO)));
        window.refresh();
        cx.stop_propagation();
    })
}
