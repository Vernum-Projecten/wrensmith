// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A field that takes the keys that a person presses, in place of a text.

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, ThemeStyled, h_flex};
use gpui_kit::{
    App, Context, FocusHandle, Focusable, InteractiveElement, IntoElement, Keystroke,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window,
    prelude::FluentBuilder, rems,
};

use crate::language::Text;
use crate::menus::SYSTEM;
use crate::menus::keys::{is_free, read};
use crate::theme::TextSizes;

/// The field. Who shows it observes it, and hears of every press.
pub(super) struct KeyField {
    name: Text,
    /// It takes the whole width, as the only part of a question.
    is_large: bool,
    focus: FocusHandle,
    pressed: Option<Keystroke>,
    /// The last press only types something, so it can be no shortcut.
    is_refused: bool,
    _hears: Subscription,
}

impl KeyField {
    pub(super) fn new(name: Text, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        // The keys can run a command now, such as the one that ends the app. This comes before it.
        let hears = cx.intercept_keystrokes(move |event, window, cx| {
            // Fails when the window closes.
            drop(this.update(cx, |this, cx| {
                if this.focus.is_focused(window) && this.press(&event.keystroke) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        });
        Self {
            name,
            is_large: false,
            focus: cx.focus_handle().tab_stop(true),
            pressed: None,
            is_refused: false,
            _hears: hears,
        }
    }

    /// Makes the same field for a question that is only about these keys.
    pub(super) const fn large(mut self) -> Self {
        self.is_large = true;
        self
    }

    /// Returns the keys in the notation of the settings file.
    pub(super) fn keys(&self) -> Option<String> {
        self.pressed.as_ref().map(|pressed| pressed.unparse(SYSTEM))
    }

    pub(super) fn pressed(&self) -> Option<&Keystroke> {
        self.pressed.as_ref()
    }

    pub(super) const fn is_refused(&self) -> bool {
        self.is_refused
    }

    /// Takes a press, and says whether it was for the field.
    fn press(&mut self, stroke: &Keystroke) -> bool {
        if is_free(stroke) {
            // What cannot stand in the file is no shortcut.
            let is_good = read(&stroke.unparse(SYSTEM)).is_some();
            self.pressed = is_good.then(|| stroke.clone());
            self.is_refused = !is_good;
            return true;
        }
        match stroke.key.as_str() {
            // With these a person leaves the field.
            "tab" | "enter" | "escape" if !stroke.modifiers.alt => false,
            "backspace" | "delete" => {
                self.pressed = None;
                self.is_refused = false;
                true
            }
            _ => {
                self.is_refused = !stroke.is_modifier_key();
                if self.is_refused {
                    self.pressed = None;
                }
                self.is_refused
            }
        }
    }
}

impl Focusable for KeyField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for KeyField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_focus = self.focus.is_focused(window);
        let value = self.pressed.as_ref().map(Kbd::format);
        let content = if let Some(pressed) = &self.pressed {
            Kbd::new(pressed.clone()).into_any_element()
        } else {
            Label::new(Text::new("editor_settings.press_keys"))
                .text_color(cx.theme().muted_foreground)
                .into_any_element()
        };
        let focus = self.focus.clone();
        h_flex()
            .id("keys")
            .test_support()
            .role(Role::TextInput)
            .aria_label(self.name)
            .when_some(value, StatefulInteractiveElement::aria_value)
            .track_focus(&self.focus)
            .on_click(move |_, window, cx| focus.focus(window, cx))
            .flex_row_dir(cx)
            .max_w_full()
            .min_h(rems(2.))
            .when(!self.is_large, |this| this.w(rems(11.)))
            .when(self.is_large, |this| {
                this.w_full().min_h(rems(3.5)).justify_center()
            })
            .px_2()
            .bg_field(cx)
            .border_1()
            .border_color(cx.theme().input)
            .rounded(cx.theme().radius)
            .when(has_focus, |this| this.focus_ring_style(window, cx))
            .child(content)
    }
}
