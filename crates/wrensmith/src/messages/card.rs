// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How a message looks.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Pixels, ScrollHandle,
    SharedString, Styled, TestSupportExt, Window, actions, div, prelude::FluentBuilder, rems,
};

use super::{Card, Message, card_in, close, is_early, seen, skip_the_list, waiting};
use crate::language::Text;
use crate::menus::Menus;
use crate::theme::TextSizes;
use crate::window::{closes_window, reading, sizes_window};

actions!(
    wrensmith,
    [
        /// Closes the message that has the focus.
        CloseMessage,
    ]
);

const CONTEXT: &str = "Message";
/// GPUI Kit draws messages outside the view of the window, so the card has the shortcuts and
/// the commands of the window itself.
const CONTEXTS: &str = "Wrensmith Message";

/// The space that the card of GPUI Kit keeps above and below its content, in root sizes.
const AROUND: f32 = 2.;

pub(crate) fn add_items(menus: &mut Menus) {
    menus.shortcut("escape", Box::new(CloseMessage), CONTEXT);
}

pub(super) fn card(message: Rc<Message>) -> Notification {
    let scroll = ScrollHandle::new();
    Notification::new()
        .id::<Card>()
        .with_type(message.kind)
        .autohide(false)
        // The close button of GPUI Kit only shows under the mouse, so ours stands below.
        .closable(false)
        .content(move |_, window, cx| {
            // Runs when this drawing is done.
            window.defer(cx, skip_the_list);
            // Large text in a small window needs more room than there is.
            let margins = &cx.theme().notification.margins;
            let around = window.rem_size() * AROUND;
            let room = window.viewport_size().height - margins.top - margins.bottom - around;
            content(&message, &scroll, room, window, cx)
        })
}

/// Draws the message as a part of the window, below what the window is for.
pub(super) fn beside(
    message: &Rc<Message>,
    scroll: &ScrollHandle,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (icon, colour) = match message.kind {
        NotificationType::Info => (IconName::Info, theme.info),
        NotificationType::Success => (IconName::CircleCheck, theme.success),
        NotificationType::Warning => (IconName::TriangleAlert, theme.warning),
        NotificationType::Error => (IconName::CircleX, theme.danger),
    };
    // What the window is for keeps the most room.
    let room = window.viewport_size().height * 0.4;
    h_flex()
        .flex_row_dir(cx)
        .flex_shrink_0()
        .items_start()
        .w_full()
        .gap_3()
        .p_4()
        .bg(theme.background)
        .border_t_1()
        .border_color(theme.border)
        .child(Icon::new(icon).small().flex_shrink_0().text_color(colour))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(content(message, scroll, room, window, cx)),
        )
        .into_any_element()
}

fn content(
    message: &Rc<Message>,
    scroll: &ScrollHandle,
    room: Pixels,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let offers = message.offers.iter().map(|offer| {
        let act = Rc::clone(&offer.act);
        button(offer.id, offer.name).on_click(move |_, _, cx| act(cx))
    });
    let focus = card_in(window, cx);
    let card = sizes_window(closes_window(v_flex()));
    reading::scrolls_with_keys(card, scroll)
        .id("message")
        .test_support()
        .key_context(CONTEXTS)
        .when_some(focus, |card, focus| card.track_focus(&focus))
        .on_action({
            let message = Rc::clone(message);
            move |_: &CloseMessage, _, cx| close(&message, cx)
        })
        // A click for what was here before must not press a button of the message.
        .capture_any_mouse_down(|_, window, cx| {
            if is_early(window, cx) {
                cx.stop_propagation();
            }
        })
        .child(seen())
        .max_h(room)
        .gap_2()
        .text_normal()
        .child(reading::text("words", scroll, parts(message, cx)))
        .child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .flex_shrink_0()
                .pt_1()
                .gap_2()
                .children(offers)
                .child(
                    button("close-message", Text::new("message.close")).on_click({
                        let message = Rc::clone(message);
                        move |_, _, cx| close(&message, cx)
                    }),
                ),
        )
        .into_any_element()
}

/// Returns the title, the lines, and how many messages wait.
fn parts(message: &Message, cx: &App) -> Vec<AnyElement> {
    // A notification says nothing by itself to a screen reader, so its words are live.
    let title = LiveRegion::new("title", (message.title)())
        .w_full()
        .flex_shrink_0()
        .line_height(rems(1.25))
        .font_semibold();
    let lines = message.lines.iter().enumerate();
    let lines = lines.map(|(row, line)| {
        LiveRegion::new(("line", row), line())
            .w_full()
            .flex_shrink_0()
            .into_any_element()
    });
    let waiting = u64::try_from(waiting(cx)).unwrap_or(u64::MAX);
    let more = (waiting > 0).then(|| {
        Label::new(Text::new("message.waiting").count(waiting, &[]))
            .id("waiting")
            .w_full()
            .flex_shrink_0()
            .text_small()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    });
    let mut parts = vec![title.into_any_element()];
    parts.extend(lines);
    parts.extend(more);
    parts
}

/// Makes a button whose name continues on the next line when it is long.
pub(crate) fn button(id: &'static str, name: Text) -> Button {
    Button::new(id)
        .small()
        .accessibility_label(name)
        .h_auto()
        .max_w_full()
        .py_1()
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_normal()
                .child(SharedString::from(name)),
        )
}
