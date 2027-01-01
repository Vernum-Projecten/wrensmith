// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, div, rems,
};
use wrensmith_build::computer::{Help, State};

use super::{Computer, Row, the, words};
use crate::language::Text;
use crate::pieces::{
    WithTip, button, button_with_icon, card, command, heading, link, mark, muted, text,
};
use crate::theme::TextSizes;
use crate::window::reading;

/// The page with every part.
pub(crate) struct Page {
    computer: Entity<Computer>,
    _changes: Subscription,
}

impl Page {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let computer = the(cx);
        Self {
            _changes: cx.observe(&computer, |_, _, cx| cx.notify()),
            computer,
        }
    }

    /// Makes the page with an entity of its own.
    pub(crate) fn build(cx: &mut App) -> Entity<Self> {
        cx.new(Self::new)
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let computer = self.computer.read(cx);
        let rows = computer.rows();
        let is_checking = computer.is_checking();
        let waits_for = computer.waits_for();
        let lacks_something = !is_checking && computer.lacks_something();
        let has_no_answer = rows.iter().any(|row| row.found.is_none());
        let (title, what) = if is_checking && has_no_answer {
            (
                Text::new("computer.title.checking"),
                Text::new("computer.text.checking"),
            )
        } else if computer.was_stopped() {
            (
                Text::new("computer.title.stopped"),
                Text::new("computer.text.stopped"),
            )
        } else if super::is_only_not_seen(&computer.missing()) {
            (
                Text::new("computer.title.not_seen"),
                Text::new("computer.text.not_seen"),
            )
        } else if !computer.missing().is_empty() {
            (
                Text::new("computer.title.missing"),
                Text::new("computer.text.missing"),
            )
        } else if rows
            .iter()
            .any(|row| row.part.is_needed() && !row.is_fine())
        {
            (
                Text::new("computer.title.unknown"),
                Text::new("computer.text.unknown"),
            )
        } else {
            (
                Text::new("computer.title.ready"),
                Text::new("computer.text.ready"),
            )
        };
        let doubt = computer.doubt().map(|words| warning(words, cx));
        let (needed, other): (Vec<_>, Vec<_>) =
            rows.iter().cloned().partition(|row| row.part.is_needed());
        let button = if waits_for.is_some() {
            button_with_icon(
                "stop-checking",
                IconName::Square,
                Text::new("computer.stop"),
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.computer.update(cx, super::Computer::stop);
            }))
        } else {
            button("check-again", Text::new("computer.check_again"))
                .when(lacks_something, ButtonVariants::primary)
                .off_because(is_checking.then(|| Text::new("computer.still_checking")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.computer.update(cx, super::Computer::check);
                }))
        };
        let page = v_flex().id("computer").test_support().p_6().child(
            reading::column(cx)
                .max_w(rems(51.))
                .gap_4()
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            LiveRegion::new("title", title)
                                .w_full()
                                .text_xl()
                                .font_semibold(),
                        )
                        .child(muted("what", what, cx)),
                )
                .children(doubt)
                .child(group(Text::new("computer.needed"), "needed", needed, cx))
                .child(group(Text::new("computer.useful"), "useful", other, cx))
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .justify_flex_end()
                        .gap_3()
                        .children(waits_for.map(|words| {
                            let words = LiveRegion::new("waits-for", words).w_full();
                            div().flex_1().min_w(rems(14.)).child(words)
                        }))
                        .child(button),
                ),
        );
        reading::page(page, window, cx)
    }
}

/// Draws the reason why a part can be there and still count as missing.
pub(crate) fn warning(words: Text, cx: &App) -> AnyElement {
    card(cx)
        .id("doubt")
        .test_support()
        .p_4()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .items_start()
                .gap_3()
                .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
                .child(div().flex_1().min_w_0().child(text("doubt-words", words))),
        )
        .into_any_element()
}

fn group(name: Text, id: &'static str, parts: Vec<Row>, cx: &App) -> impl IntoElement {
    card(cx)
        .id(id)
        .test_support()
        .child(div().px_4().pt_3().pb_1().child(heading("group", name)))
        .children(rows(parts, cx))
}

/// Draws a row for each part: what it is, whether it is there, and how to get it.
pub(crate) fn rows(parts: Vec<Row>, cx: &App) -> Vec<AnyElement> {
    let rows = parts.into_iter().enumerate();
    rows.map(|(place, row)| draw(&row, place > 0, cx)).collect()
}

fn draw(row: &Row, has_line: bool, cx: &App) -> AnyElement {
    let sign = match row.state() {
        _ if row.is_checking => Spinner::new().into_any_element(),
        Some(State::Missing(_) | State::TooOld { .. }) if row.part.is_needed() => {
            mark(IconName::CircleX)
                .text_color(cx.theme().danger)
                .into_any_element()
        }
        Some(State::Unknown(_) | State::NotSeen(_)) => mark(IconName::CircleQuestionMark)
            .text_color(cx.theme().warning)
            .into_any_element(),
        None | Some(State::Missing(_) | State::TooOld { .. }) => mark(IconName::Circle)
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
        Some(State::Found(_) | State::NotUsed) => mark(IconName::Check)
            .text_color(cx.theme().success)
            .into_any_element(),
    };
    let found = match &row.found {
        Some(found) => words::state(found),
        None if row.is_checking => Text::new("computer.state.checking").into(),
        None => Text::new("computer.state.not_checked").into(),
    };
    let help = row.found.iter().flat_map(|found| &found.help).enumerate();
    let help = help.map(|(place, help)| match help {
        Help::Command(line) => command("command", place, *line, cx),
        Help::Page(page) => h_flex()
            .flex_row_dir(cx)
            .child(link(
                ("page", place),
                Text::new("computer.how_to_install"),
                page,
                cx,
            ))
            .into_any_element(),
    });
    h_flex()
        .id(name_of(row))
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .items_start()
        .gap_3()
        .px_4()
        .py_3()
        .when(has_line, |this| {
            this.border_t_1().border_color(cx.theme().border)
        })
        // Each sign gets the same room, so the words do not jump when an answer comes.
        .child(
            div()
                .flex_shrink_0()
                .pt_1()
                .child(h_flex().size(rems(1.25)).justify_center().child(sign)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(heading("name", words::name(row.part)))
                .child(muted("purpose", words::purpose(row.part), cx).text_small())
                .child(text("state", found))
                .children(help),
        )
        .into_any_element()
}

/// Returns the permanent name of a row, for tests and for the state of its parts.
fn name_of(row: &Row) -> &'static str {
    use wrensmith_build::computer::Part;
    match row.part {
        Part::Rust => "part-rust",
        Part::AppleTools => "part-apple-tools",
        Part::VisualStudio => "part-visual-studio",
        Part::CCompiler => "part-c-compiler",
        Part::LinuxLibraries => "part-linux-libraries",
        Part::Git => "part-git",
        _ => "part-other",
    }
}
