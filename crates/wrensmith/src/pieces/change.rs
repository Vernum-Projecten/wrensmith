// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A change of a file of the person, as they read it before it is written.

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, rems,
};
use wrensmith_project::Foreign;
use wrensmith_project::loader::{ChangedLine, LineKind, TextChange};

use super::{card, text};
use crate::language::Text;

/// How strong the colour behind a line is, so that its text stays easy to read.
const TINT: f32 = 0.15;

/// Shows the lines of one file that go and the new ones, whole at every size of the text.
///
/// `Diff` of GPUI Kit 1.2.0 needs a fixed height and scrolls inside it, and a long line then hides the new one
/// below it. A person agrees to these lines, so all of them stand there.
pub(crate) fn change(change: &TextChange, cx: &App) -> Div {
    let name = change.file.to_string_lossy().replace('\\', "/");
    let name = Foreign::from(name).to_string();
    let lines = change.lines();
    let digits = lines.iter().map(|line| line.number.to_string().len());
    let digits = digits.max().unwrap_or(1);
    let rows = lines.iter().enumerate();
    card(cx)
        .overflow_hidden()
        .font_family(cx.theme().mono_font_family.clone())
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(text("file", name).font_medium()),
        )
        .child(
            v_flex()
                .py_1()
                .children(rows.map(|(place, line)| row(place, line, digits, cx))),
        )
}

fn row(place: usize, line: &ChangedLine<'_>, digits: usize, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (sign, colour, name) = match line.kind {
        LineKind::Stays => ("", None, Text::new("change.stays")),
        LineKind::Goes => ("-", Some(theme.danger), Text::new("change.goes")),
        LineKind::New => ("+", Some(theme.success), Text::new("change.new")),
    };
    let words = Foreign::from(line.text.to_owned()).to_string();
    let number = line.number.to_string();
    let name = name.with(&[("number", &number), ("line", &words)]);
    let number = Label::new(format!("{number:>digits$}")).text_color(theme.muted_foreground);
    let sign = Label::new(sign).text_color(colour.unwrap_or(theme.foreground));
    let mut row = h_flex()
        .id(("line", place))
        .test_support()
        .role(Role::Label)
        .aria_label(name)
        .w_full()
        .items_start()
        .px_3()
        .py_0p5()
        // Code stands at the left in every language, and the numbers end at one place.
        .child(div().flex_shrink_0().pr_2().child(number))
        .child(div().w(rems(1.)).flex_shrink_0().child(sign))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Label::new(words).whitespace_normal()),
        );
    if let Some(colour) = colour {
        row = row.bg(colour.opacity(TINT));
    }
    row.into_any_element()
}
