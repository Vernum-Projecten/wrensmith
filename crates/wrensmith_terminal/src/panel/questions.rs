// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClipboardItem, Context, FocusHandle, Role, SharedString, TestSupportExt as _, Window, div,
};
use wrensmith_ui_open::{Address, open_address};

use super::{TerminalPanel, scaled};
use crate::running::Command;
use crate::words::{Words, shown};

/// How many addresses are offered at once: the ones that are nearest to the cursor.
const ADDRESSES: usize = 8;
/// How much of a pasted text the question shows. A person who wants to read more reads it where it
/// comes from.
const PREVIEW: usize = 4_000;

impl TerminalPanel {
    /// Shows text that would run at once, and pastes it when the person agrees.
    pub(super) fn ask_to_paste(&self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let focus = self.focus.clone();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let this = this.clone();
            let whole = text.clone();
            alert
                .title(SharedString::from(Words::new("terminal.paste.title")))
                .description(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(SharedString::from(Words::new("terminal.paste.text")))
                        .child(preview(&text, cx)),
                )
                .width(scaled(448., cx))
                .on_close(give_back(focus.clone()))
                .confirm()
                .ok_text(Words::new("terminal.paste.paste"))
                // Enter says no then. A person who is used to pasting presses it without reading.
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(Words::new("terminal.paste.cancel"))
                .on_ok(move |_, _, cx| {
                    let command = Command::Paste {
                        text: whole.clone(),
                        agreed: true,
                    };
                    // NOTE: a terminal that was closed gets no text.
                    drop(this.update(cx, |this, cx| {
                        this.reader.wrote(&whole, cx);
                        this.send(command);
                    }));
                    true
                })
        });
    }

    /// Asks which of the addresses on the screen to open.
    pub(super) fn ask_which_link(&self, window: &mut Window, cx: &mut Context<Self>) {
        let mut addresses = self
            .frame
            .as_ref()
            .map_or_default(|frame| frame.addresses());
        addresses.truncate(ADDRESSES);
        let focus = self.focus.clone();
        match addresses.as_slice() {
            [] => {
                window.open_alert_dialog(cx, move |alert, _, cx| {
                    alert
                        .title(SharedString::from(Words::new("terminal.link.none_title")))
                        .description(SharedString::from(Words::new("terminal.link.none")))
                        .width(scaled(400., cx))
                        .on_close(give_back(focus.clone()))
                        .ok_text(Words::new("terminal.paste.close"))
                });
            }
            [address] => self.ask_to_open(address, window, cx),
            _ => {
                let this = cx.weak_entity();
                window.open_dialog(cx, move |dialog, _, cx| {
                    let buttons = addresses.iter().enumerate().map(|(number, address)| {
                        let open = address.clone();
                        let this = this.clone();
                        Button::new(("terminal-address", number))
                            .outline()
                            .w_full()
                            .label(SharedString::from(address.as_str().to_owned()))
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                // The button has no room for a long address, so its host can be
                                // out of sight.
                                // NOTE: a terminal that was closed opens nothing.
                                drop(this.update(cx, |this, cx| {
                                    this.ask_to_open(&open, window, cx);
                                }));
                            })
                    });
                    dialog
                        .title(SharedString::from(Words::new("terminal.link.which")))
                        .width(scaled(560., cx))
                        .on_close(give_back(focus.clone()))
                        .child(div().flex().flex_col().gap_2().children(buttons))
                });
            }
        }
    }

    /// Shows where an address goes, and opens it when the person agrees.
    pub(super) fn ask_to_open(
        &self,
        address: &Address,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let address = address.clone();
        let focus = self.focus.clone();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let open = address.clone();
            let copy = SharedString::from(address.as_str().to_owned());
            alert
                .title(SharedString::from(Words::new("terminal.link.title")))
                .description(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            Words::new("terminal.link.text").with(&[("host", address.goes_to())]),
                        )
                        .child(preview(address.as_str(), cx))
                        .child(
                            div().flex().child(
                                Button::new("terminal-copy-address")
                                    .link()
                                    // The question puts the focus on its first control, and Enter
                                    // has to open the address.
                                    .tab_index(1)
                                    .label(Words::new("terminal.link.copy"))
                                    .on_click(move |_, window, cx| {
                                        let text = copy.to_string();
                                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                                        window.close_dialog(cx);
                                    }),
                            ),
                        ),
                )
                .width(scaled(448., cx))
                .on_close(give_back(focus.clone()))
                .confirm()
                .ok_text(Words::new("terminal.link.open"))
                .cancel_text(Words::new("terminal.link.cancel"))
                .on_ok(move |_, _, cx| {
                    open_address(&open, cx);
                    true
                })
        });
    }
}

/// Says that a text is too long for a terminal.
pub(super) fn refuse_to_paste(window: &mut Window, cx: &mut App) {
    window.open_alert_dialog(cx, |alert, _, cx| {
        alert
            .title(SharedString::from(Words::new(
                "terminal.paste.too_long_title",
            )))
            .description(SharedString::from(Words::new("terminal.paste.too_long")))
            .width(scaled(400., cx))
            .ok_text(Words::new("terminal.paste.close"))
    });
}

/// Shows foreign text in a box, with every sign that could mislead as its number.
fn preview(text: &str, cx: &App) -> impl IntoElement + use<> {
    let mut signs = text.chars();
    let mut start: String = signs.by_ref().take(PREVIEW).collect();
    if signs.next().is_some() {
        start.push('…');
    }
    let text = SharedString::from(shown(&start));
    let theme = cx.theme();
    div()
        .id("terminal-preview")
        .role(Role::Label)
        .aria_label(text.clone())
        .test_support()
        .max_h_48()
        .overflow_y_scroll()
        .p_2()
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .font_family(theme.mono_font_family.clone())
        .text_color(theme.foreground)
        .text_sm()
        .child(text)
}

/// Gives the focus back to the terminal, also when the person says no.
fn give_back(
    focus: FocusHandle,
) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| focus.focus(window, cx)
}
