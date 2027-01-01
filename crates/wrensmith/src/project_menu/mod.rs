// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The button with the project of a window, and the menu that leads to the other ones.

mod chooser;
mod rows;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Sizable, h_flex};
use gpui_kit::{
    Anchor, App, AppContext, Context, DismissEvent, Entity, Focusable, IntoElement, ParentElement,
    Render, RenderOnce, SharedString, Styled, Subscription, Window, div, rems,
};

use crate::language::Text;
use crate::pieces::{Flat, WithTip};
use crate::project::Project;
use crate::projects::{self, Badge};
use crate::theme::TextSizes;
use chooser::{Chooser, width};

/// A narrower window has no room for the name, in root sizes.
const NARROW: f32 = 64.;

pub(crate) struct ProjectMenu {
    chooser: Entity<Chooser>,
    is_open: bool,
    _changes: [Subscription; 2],
}

impl ProjectMenu {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chooser = cx.new(|cx| Chooser::new(window, cx));
        let projects = projects::the(cx);
        Self {
            _changes: [
                // It also tells when a project changes, such as its name.
                cx.observe(&projects, |_, _, cx| cx.notify()),
                cx.subscribe(&chooser, |this, _, _: &DismissEvent, cx| {
                    this.turn(false, cx);
                }),
            ],
            chooser,
            is_open: false,
        }
    }

    fn turn(&mut self, is_open: bool, cx: &mut Context<Self>) {
        self.is_open = is_open;
        self.chooser
            .update(cx, |chooser, _| chooser.is_open = is_open);
        cx.notify();
    }

    fn button(project: &Project, window: &Window, cx: &App) -> Button {
        let name = project.name();
        let is_narrow = window.viewport_size().width < rems(NARROW).to_pixels(window.rem_size());
        let badge = badge_of(project);
        let label = Text::new("project_menu.button").with(&[("name", &name)]);
        Button::new("project-menu")
            .flat(cx)
            .small()
            .dropdown_caret(true)
            .accessibility_label(label)
            .with_tip(Text::new("project_menu.tip"))
            .child(Name {
                badge,
                name: (!is_narrow).then_some(name),
            })
    }
}

/// Makes the badge of an open project, the same one as in the list of projects.
fn badge_of(project: &Project) -> Badge {
    let name = project.name();
    let package = project.game_name();
    Badge::of(&name, package.as_deref().unwrap_or(&name))
}

/// What stands on the button.
#[derive(IntoElement)]
struct Name {
    badge: Badge,
    name: Option<SharedString>,
}

impl RenderOnce for Name {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        h_flex()
            .flex_row_dir(cx)
            .gap_2()
            .min_w_0()
            .child(self.badge.draw(rems(1.25), cx))
            .children(
                self.name
                    .map(|name| div().max_w(rems(14.)).truncate().text_normal().child(name)),
            )
    }
}

impl Render for ProjectMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(project) = projects::of_window(window, cx) else {
            return div().into_any_element();
        };
        let button = Self::button(project.read(cx), window, cx);
        let chooser = self.chooser.clone();
        let this = cx.weak_entity();
        Popover::new("projects-menu")
            .anchor(Anchor::TopLeft)
            .p_0()
            .w(width(window))
            .track_focus(&self.chooser.focus_handle(cx))
            .open(self.is_open)
            .on_open_change(move |is_open, window, cx| {
                // Fails when the window closes.
                drop(this.update(cx, |this, cx| {
                    if *is_open {
                        this.chooser
                            .update(cx, |chooser, cx| chooser.begin(window, cx));
                    }
                    this.turn(*is_open, cx);
                }));
            })
            .trigger(button)
            .content(move |_, _, _| chooser.clone())
            .into_any_element()
    }
}
