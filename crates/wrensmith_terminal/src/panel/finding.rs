// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, Div, Entity, KeyDownEvent, Role, SharedString, Subscription, Window,
    div, rems,
};

use super::{Find, FindNext, FindPrevious, TerminalPanel};
use crate::running::Command;
use crate::words::Words;

/// Is an open search.
#[derive(Debug)]
pub(super) struct Finding {
    field: Entity<InputState>,
    _subscription: Subscription,
}

impl TerminalPanel {
    /// Opens the bar, or goes back to it.
    pub(super) fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        if self.finding.is_none() {
            let field = cx.new(|cx| InputState::new(window, cx));
            let subscription = cx.subscribe_in(&field, window, Self::field_changed);
            self.finding = Some(Finding {
                field,
                _subscription: subscription,
            });
        }
        if let Some(finding) = &self.finding {
            finding.field.update(cx, |field, cx| {
                field.focus(window, cx);
                field.select_all(window, cx);
            });
        }
        cx.notify();
    }

    fn field_changed(
        &mut self,
        field: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.send(Command::Search(field.read(cx).value().to_string()));
            }
            // The newest lines are at the bottom, so Enter goes up to older ones.
            InputEvent::PressEnter { shift, .. } => {
                self.send(Command::SearchFurther { up: !shift });
            }
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    fn stop_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = None;
        self.send(Command::Search(String::new()));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Returns the bar while a search is open.
    pub(super) fn find_bar(
        &self,
        _: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let finding = self.finding.as_ref()?;
        let has_text = !finding.field.read(cx).value().is_empty();
        let found = self.frame.as_ref().and_then(|frame| frame.found);
        let found = found.filter(|_| has_text);
        let count: SharedString = match found {
            None => SharedString::default(),
            Some(found) if found.count == 0 => Words::new("terminal.find.none").into(),
            Some(found) => {
                let current = found.current.unwrap_or_default().to_string();
                let count = found.count.to_string();
                let words = match (found.current, found.more) {
                    (None, _) => Words::new("terminal.find.found"),
                    (Some(_), true) => Words::new("terminal.find.many"),
                    (Some(_), false) => Words::new("terminal.find.count"),
                };
                words.with(&[("current", &current), ("count", &count)])
            }
        };
        let has_none = found.is_none_or(|found| found.count == 0);
        let nowhere = has_none.then(|| Words::new("terminal.find.nowhere"));
        let theme = cx.theme();
        let icon = |id, icon, name, off| icon_button(id, icon, name, off, cx);
        Some(
            bar()
                .border_color(theme.border)
                .bg(theme.background)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                        cx.stop_propagation();
                        this.stop_finding(window, cx);
                    }
                }))
                .child(
                    div().flex_1().min_w_32().child(
                        Input::new(&finding.field)
                            .id("terminal-find")
                            .aria_label(Words::new("terminal.find.label"))
                            .small(),
                    ),
                )
                .child(
                    div()
                        .id("terminal-found")
                        .role(Role::Status)
                        .aria_label(count.clone())
                        .test_support()
                        .min_w_20()
                        .text_color(if has_text && has_none {
                            theme.danger
                        } else {
                            theme.muted_foreground
                        })
                        .child(count),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(
                            icon(
                                "terminal-find-previous",
                                IconName::ChevronUp,
                                Words::new("terminal.find.previous"),
                                nowhere,
                            )
                            .on_click(cx.listener(
                                |_, _: &ClickEvent, window, cx| {
                                    window.dispatch_action(Box::new(FindPrevious), cx);
                                },
                            )),
                        )
                        .child(
                            icon(
                                "terminal-find-next",
                                IconName::ChevronDown,
                                Words::new("terminal.find.next"),
                                nowhere,
                            )
                            .on_click(cx.listener(
                                |_, _: &ClickEvent, window, cx| {
                                    window.dispatch_action(Box::new(FindNext), cx);
                                },
                            )),
                        )
                        .child(
                            icon(
                                "terminal-find-close",
                                IconName::Close,
                                Words::new("terminal.find.close"),
                                None,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.stop_finding(window, cx);
                                },
                            )),
                        ),
                ),
        )
    }
}

fn bar() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_2()
        .py_1()
        .border_b_1()
        .text_sm()
}

/// Makes a button that is off when there is a reason, and then says the reason.
#[expect(clippy::disallowed_methods, reason = "it gives the reason beside it")]
fn icon_button(
    id: &'static str,
    icon: IconName,
    name: Words,
    off: Option<Words>,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    // As `flat` of the app: `ghost` of GPUI Kit is blue under the mouse when a chosen item of a menu is.
    let fill = if theme.accent == theme.list_active {
        theme.list_hover
    } else {
        theme.accent
    };
    let fill = if theme.is_dark() {
        fill.opacity(0.5)
    } else {
        fill
    };
    let look = ButtonCustomVariant::new(cx)
        .hover(fill)
        .active(theme.secondary_active);
    let mut button = Button::new(id)
        .custom(look)
        .small()
        .icon(icon)
        .accessibility_label(name)
        .disabled(off.is_some());
    // `Button::tooltip` of GPUI Kit 1.2.0 stays on one line, so this takes the tip of GPUI.
    button.interactivity().tooltip(move |window, cx| {
        let tip = Tooltip::new(SharedString::from(off.unwrap_or(name)));
        tip.max_w(rems(20.)).build(window, cx)
    });
    button
}
