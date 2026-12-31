// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{IconName, Sizable};
use gpui_kit::{Context, IntoElement, Render, Window};

use crate::language::Text;
use crate::menus::WINDOW_CONTEXT;
use crate::palette::OpenPalette;
use crate::pieces::WithTip;

/// The button that opens the command palette.
pub(super) struct Search;

impl Render for Search {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = Text::new("bar.find");
        Button::new("find-command")
            .ghost()
            .small()
            .icon(IconName::Search)
            .accessibility_label(name)
            .with_tip_and_keys(name, &OpenPalette, WINDOW_CONTEXT)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenPalette), cx))
    }
}
