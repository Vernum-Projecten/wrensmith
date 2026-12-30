// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with what the compiler has to say.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use wrensmith_build::{BuildMessage, Weight};

use super::Project;
use crate::language::Text;
use crate::panels::documents::Open;
use crate::pieces::{mark, muted, text};
use crate::theme::TextSizes;
use crate::window::reading;

/// So many messages stand in the panel. More of them help nobody.
const MOST_SHOWN: usize = 100;

/// Returns the command that goes to this panel.
pub(super) fn open() -> Open {
    Open {
        tab: "problems".into(),
    }
}

pub(super) struct Problems {
    project: Entity<Project>,
    focus: FocusHandle,
    _changes: Subscription,
}

impl Problems {
    pub(super) fn new(project: Entity<Project>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            _changes: cx.observe(&project, |_, _, cx| cx.notify()),
            project,
            focus: cx.focus_handle(),
        }
    }
}

impl Focusable for Problems {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Problems {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let told = &self.project.read(cx).build;
        let nothing = told
            .messages
            .is_empty()
            .then(|| muted("nothing", Text::new("problems.none"), cx));
        let shown = told.messages.iter().take(MOST_SHOWN).enumerate();
        let rows: Vec<_> = shown.map(|(place, one)| row(place, one, cx)).collect();
        let all = told.errors.saturating_add(told.warnings);
        let hidden = all.saturating_sub(u64::try_from(rows.len()).unwrap_or(u64::MAX));
        let more = (hidden > 0).then(|| {
            let words = Text::new("build.more_messages").count(hidden, &[]);
            muted("more", words, cx)
        });
        let list = v_flex()
            .id("problems")
            .test_support()
            .track_focus(&self.focus)
            .p_3()
            .gap_2()
            .children(nothing)
            .children(rows)
            .children(more);
        reading::page(list, window, cx)
    }
}

fn row(place: usize, one: &BuildMessage, cx: &App) -> impl IntoElement + use<> {
    let (icon, colour, weight) = match one.weight {
        Weight::Error => (
            IconName::CircleX,
            cx.theme().danger,
            Text::new("build.error"),
        ),
        Weight::Warning => (
            IconName::TriangleAlert,
            cx.theme().warning,
            Text::new("build.warning"),
        ),
    };
    let where_it_is = one.place.as_ref().map(|place| {
        muted("place", format!("{}:{}", place.file, place.line), cx)
            .text_small()
            .font_family(cx.theme().mono_font_family.clone())
    });
    h_flex()
        .id(("problem", place))
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .flex_shrink_0()
        .items_start()
        .gap_2()
        .child(
            div()
                .id("weight")
                .aria_label(weight)
                .role(Role::Image)
                .child(mark(icon).text_color(colour)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(text("message", one.message.to_string()))
                .children(where_it_is),
        )
}
