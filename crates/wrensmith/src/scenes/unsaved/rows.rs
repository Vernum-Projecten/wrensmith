// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How a question shows scenes with unsaved work: a row for each one, in words that scroll above the buttons.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, FocusHandle, InteractiveElement, IntoElement, ParentElement, Pixels,
    ScrollHandle, SharedString, Styled, div, px, rems,
};
use wrensmith_link::message::PathInProject;
use wrensmith_project::Foreign;

use super::How;
use crate::kinds::Kind;
use crate::language::Text;
use crate::pieces::{mark, muted, text};
use crate::scenes::name;
use crate::theme::{TextSizes, scaled};
use crate::window::reading;

/// How far the bar goes into the edge of the dialog, which GPUI Kit gives 16 pixels.
#[expect(
    clippy::disallowed_methods,
    reason = "the edge of a dialog does not grow with the text"
)]
const EDGE: Pixels = px(12.);

/// Draws the words of a question about unsaved work. The mouse and the arrow and page keys reach all of them, also with large
/// text in a small window.
pub(crate) fn words_of_a_question(
    id: &'static str,
    scroll: &ScrollHandle,
    focus: Option<&FocusHandle>,
    words: AnyElement,
    cx: &App,
) -> impl IntoElement + use<> {
    reading::scrolls_with_keys(v_flex(), scroll)
        .id(id)
        .when_some(focus, InteractiveElement::track_focus)
        .test_support()
        .text_normal()
        .w_full()
        .min_h_0()
        .max_h(scaled(400., cx))
        // The bar stands in the edge of the dialog, so the list is as wide as the buttons below it. With large text the bar
        // has more room than that edge, and the list is a little narrower.
        .child(
            v_flex()
                .min_h_0()
                .mr(-EDGE)
                .child(reading::text("unsaved-words", scroll, [words])),
        )
}

/// What a row says about a scene.
pub(super) struct About<'a> {
    pub(super) scene: &'a PathInProject,
    pub(super) folder: SharedString,
    pub(super) how: &'a How,
    /// Its work is in another place too.
    pub(super) has_copy: bool,
    /// Only the app still has it.
    pub(super) is_gone: bool,
    pub(super) says: Option<SharedString>,
}

/// Draws the row of one scene with unsaved work.
pub(super) fn draw<B: IntoElement>(
    place: usize,
    about: About<'_>,
    button: Option<B>,
    cx: &App,
) -> impl IntoElement + use<B> {
    let says_gone = about.is_gone && !about.has_copy;
    let theme = cx.theme();
    let sign = match about.how {
        How::Waits if about.has_copy => mark(IconName::CircleCheck)
            .text_color(theme.success)
            .into_any_element(),
        How::Waits if says_gone => mark(IconName::TriangleAlert)
            .text_color(theme.warning)
            .into_any_element(),
        How::Waits => Kind::Scene
            .icon(cx)
            .size(rems(1.25))
            .flex_shrink_0()
            .into_any_element(),
        How::IsSaving => div()
            .flex_shrink_0()
            .child(Spinner::new().small())
            .into_any_element(),
        How::Failed(_) => mark(IconName::CircleX)
            .text_color(theme.danger)
            .into_any_element(),
    };
    h_flex()
        .id(("unsaved", place))
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .items_start()
        .gap_3()
        .p_3()
        .when(place > 0, |this| {
            this.border_t_1().border_color(theme.border)
        })
        .child(sign)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(text("name", name(about.scene)).font_semibold())
                .child(muted("folder", about.folder, cx).text_small())
                .children(says_gone.then(|| text("gone", Text::new("unsaved.gone")).text_small()))
                .children(about.says.map(|says| text("says", says).text_small()))
                .children(button),
        )
}

/// Draws the rows in a frame.
pub(super) fn list(rows: impl IntoIterator<Item = impl IntoElement>, cx: &App) -> impl IntoElement {
    v_flex()
        .id("unsaved-list")
        .w_full()
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .children(rows)
}

/// Returns the folder of a scene inside its project, for a person.
pub(super) fn folder_of(scene: &PathInProject) -> String {
    let folder = scene.as_str().rsplit_once('/');
    Foreign::<String>::from(folder.map_or("", |(folder, _)| folder)).to_string()
}
