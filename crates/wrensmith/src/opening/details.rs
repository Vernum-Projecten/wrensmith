// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The names behind a row of a question, and what they say.
//!
//! A project decides how many there are and how long they are. So they come in pages, and a
//! button brings the next one until everything was on the screen. Nothing is left out in silence.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    div,
};

use super::Opening;
use super::question::Row;
use crate::language::Text;
use crate::pieces::{at_start, button, mark, muted};
use crate::theme::TextSizes;

/// So many names stand on one page.
const NAMES: usize = 50;

/// So many signs stand on one page, because one name can be longer than all others together.
const SIGNS: usize = 16 * 1024;

/// A longer text goes on in the next piece.
const PIECE: usize = 4 * 1024;

/// One name behind a row, and what it says.
#[derive(Clone, Debug)]
pub(super) struct Detail {
    pub(super) name: SharedString,
    pub(super) text: Option<SharedString>,
    /// Shows what it is about before a person reads it. The words say the same.
    pub(super) sign: Option<IconName>,
}

impl Detail {
    pub(super) fn name(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            text: None,
            sign: None,
        }
    }

    pub(super) fn with(name: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::name(name)
        }
    }

    fn signs(&self) -> usize {
        let text = self.text.as_ref().map_or(0, |text| text.len());
        self.name.len().saturating_add(text)
    }

    /// Cuts what is too long for one page into several that follow each other.
    fn pieces(self) -> Vec<Self> {
        if self.signs() <= PIECE {
            return vec![self];
        }
        let names = cut(&self.name).into_iter().map(Self::name);
        let texts = self.text.iter().flat_map(|text| cut(text));
        let texts = texts.map(|text| Self::with("", text));
        let mut pieces: Vec<_> = names.chain(texts).collect();
        if let Some(first) = pieces.first_mut() {
            first.sign = self.sign;
        }
        pieces
    }
}

/// Cuts a text at its lines where that is possible.
fn cut(text: &str) -> Vec<SharedString> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    for line in text.split_inclusive('\n') {
        if !piece.is_empty() && piece.len().saturating_add(line.len()) > PIECE {
            pieces.push(std::mem::take(&mut piece).into());
        }
        for sign in line.chars() {
            if piece.len() >= PIECE {
                pieces.push(std::mem::take(&mut piece).into());
            }
            piece.push(sign);
        }
    }
    if !piece.is_empty() {
        pieces.push(piece.into());
    }
    pieces
}

/// Returns how many of these stand on the first pages.
fn on_pages(details: &[Detail], pages: usize) -> usize {
    let mut shown = 0_usize;
    for _ in 0..pages {
        let mut signs = 0_usize;
        for (place, detail) in details.iter().skip(shown).take(NAMES).enumerate() {
            signs = signs.saturating_add(detail.signs());
            if place > 0 && signs > SIGNS {
                break;
            }
            shown = shown.saturating_add(1);
        }
    }
    shown
}

pub(super) fn draw(
    details: Vec<Detail>,
    row: Row,
    pages: usize,
    opening: &Entity<Opening>,
    cx: &App,
) -> AnyElement {
    let details: Vec<_> = details.into_iter().flat_map(Detail::pieces).collect();
    let shown = on_pages(&details, pages);
    let hidden = details.len().saturating_sub(shown);
    let is_last = on_pages(&details, pages.saturating_add(1)) >= details.len();
    // It fills its card, and each name has a row there.
    let is_alone = row == Row::GitAlone;
    let more = (hidden > 0).then(|| {
        let count = u64::try_from(hidden).unwrap_or(u64::MAX);
        let opening = opening.clone();
        v_flex()
            .gap_2()
            .when(is_alone, |this| this.px_4().pb_3())
            .child(
                muted("more", Text::new("trust.more").count(count, &[]), cx)
                    .text_small()
                    .text_color(cx.theme().warning),
            )
            .child(at_start(
                button("show-more", Text::new("trust.show_more"))
                    // So its text has the colour that belongs to its background, also in a contrast theme of Windows.
                    .secondary()
                    .outline()
                    .on_click(move |_, window, cx| {
                        opening.update(cx, |opening, cx| opening.next_page(row, is_last, cx));
                        window.refresh();
                    }),
                cx,
            ))
    });
    let rows = details.into_iter().take(shown).enumerate();
    let line = cx.theme().border;
    v_flex()
        .id("details")
        .test_support()
        .w_full()
        .when(!is_alone, Styled::gap_2)
        .children(rows.map(|(place, detail)| {
            let name = (!detail.name.is_empty()).then(|| {
                Label::new(detail.name)
                    .id("name")
                    .w_full()
                    .text_small()
                    .font_family(cx.theme().mono_font_family.clone())
            });
            let text = detail
                .text
                .map(|words| muted("text", words, cx).text_small());
            let sign = detail
                .sign
                .map(|sign| mark(sign).text_color(cx.theme().warning));
            h_flex()
                .flex_row_dir(cx)
                .id(("detail", place))
                .w_full()
                .gap_3()
                .when(is_alone, |this| this.px_4().py_3())
                .when(is_alone && place > 0, |this| {
                    this.border_t_1().border_color(line)
                })
                .children(sign)
                .child(div().flex_1().min_w_0().children(name).children(text))
        }))
        .children(more)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Detail, PIECE, SIGNS, cut, on_pages};

    #[test]
    fn a_long_text_comes_back_whole() {
        let lines = "command = \"./steal\"\n".repeat(1_000);
        let one_line = "é".repeat(PIECE);
        for text in [lines.as_str(), one_line.as_str(), "a", ""] {
            let pieces = cut(text);
            assert_eq!(pieces.concat(), text);
            assert!(pieces.iter().all(|piece| piece.len() <= PIECE + 4));
        }
    }

    #[test]
    fn every_detail_stands_on_some_page() {
        let short = vec![Detail::name("a"); 120];
        assert_eq!(on_pages(&short, 1), 50);
        assert_eq!(on_pages(&short, 3), 120);
        // One that is larger than a page still comes.
        let long = vec![Detail::name("a".repeat(SIGNS * 2)); 3];
        assert_eq!([1, 2, 3].map(|pages| on_pages(&long, pages)), [1, 2, 3]);
    }
}
