// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text above buttons that stay in place. When large text needs more room than there is, the
//! text scrolls with the mouse and the keyboard, and a bar shows that there is more.

use gpui_kit::base::LayoutDirection;
use gpui_kit::component::scroll::{ScrollableElement, Scrollbar, ScrollbarMode};
use gpui_kit::component::v_flex;
use gpui_kit::{
    AnyElement, App, Bounds, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Pixels, ScrollHandle, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, point,
};

/// The part of the visible text that one press of an arrow key moves.
const LINE: f32 = 0.2;
/// The same for a page key, which leaves a little of the old text.
const PAGE: f32 = 0.9;

/// Lets a whole page scroll, and brings what gets the focus with the keyboard into view.
///
/// GPUI Kit does the second only in an area that has a bar of its own.
pub(crate) fn page<E>(page: E, window: &mut Window, cx: &mut App) -> impl IntoElement + use<E>
where
    E: StatefulInteractiveElement + Styled + IntoElement + 'static,
{
    let scroll = window.use_keyed_state("page-scroll", cx, |_, _| ScrollHandle::default());
    let scroll = scroll.read(cx).clone();
    v_flex()
        .relative()
        .size_full()
        .child(page.size_full().overflow_y_scroll().track_scroll(&scroll))
        .vertical_scrollbar(&scroll)
}

/// Keeps a column that is narrower than its page at the side where a line begins.
pub(crate) fn column(cx: &App) -> Div {
    let column = v_flex().w_full();
    if LayoutDirection::global(cx).is_rtl() {
        column.ml_auto()
    } else {
        column
    }
}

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
                // Room for the bar, so that it covers no letter.
                .pr_3()
                .gap_2()
                .children(parts),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .child(Scrollbar::vertical(scroll).mode(ScrollbarMode::Always)),
        )
        // This one can hide itself. It brings what gets the focus into view.
        .vertical_scrollbar(scroll)
}

/// Lets a part scroll as a whole, with its buttons, where it gets less room than it needs. What gets the focus with the
/// keyboard comes into view.
pub(crate) fn whole(id: &'static str, part: impl IntoElement, scroll: &ScrollHandle) -> Div {
    let inside = v_flex()
        .id(id)
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .child(div().w_full().flex_shrink_0().child(part));
    let whole = v_flex()
        .relative()
        .min_h_0()
        .child(inside)
        .vertical_scrollbar(scroll);
    scrolls_with_keys(whole, scroll)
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

/// Scrolls so far down that a part of the text stands above the lower edge, and never further.
///
/// GPUI Kit brings into view what a key moved the focus to. This is for a focus that the app gives itself. Call it with
/// where the part is drawn.
pub(crate) fn shows(part: Bounds<Pixels>, scroll: &ScrollHandle, window: &Window, cx: &mut App) {
    let scroll = scroll.clone();
    window.defer(cx, move |window, _| {
        let offset = scroll.offset();
        let next = offset.y + scroll.bounds().bottom() - part.bottom();
        let most = scroll.max_offset().y;
        scroll.set_offset(point(offset.x, next.clamp(-most, Pixels::ZERO)));
        window.refresh();
    });
}
