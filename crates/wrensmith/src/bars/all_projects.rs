// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::{Context, IntoElement, Render, Window};

use crate::home::ShowProjects;
use crate::language::Text;
use crate::menus::WINDOW_CONTEXT;
use crate::pieces::WithTip;

/// The button that shows the list of projects. The project of this window stays open.
pub(super) struct AllProjects;

impl Render for AllProjects {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = Text::new("bar.all_projects");
        Button::new("all-projects")
            .ghost()
            .small()
            .icon(IconName::House)
            .accessibility_label(name)
            .with_tip_and_keys(name, &ShowProjects, WINDOW_CONTEXT)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowProjects), cx))
    }
}
