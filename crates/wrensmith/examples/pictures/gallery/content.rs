// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person reads: rows, tables, menus, messages, code and other languages.

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::badge::Badge;
use gpui_kit::component::breadcrumb::Breadcrumb;
use gpui_kit::component::description_list::DescriptionList;
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::list::ListItem;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::table::{Column, DataTable, TableDelegate, TableState};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::tree::tree;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, Size, h_flex, v_flex};
use gpui_kit::{
    App, Context, Div, IntoElement, ParentElement, Rems, SharedString, Styled, Window, div, rems,
};
use wrensmith::theme::{TextSizes, scaled};

use super::{Gallery, card, row, text};

/// A text in each writing that the app has to show.
pub(crate) const LANGUAGES: [(&str, &str); 9] = [
    ("English", "The scene is saved"),
    ("Greek", "Αποθηκεύτηκε"),
    ("Russian", "Сцена сохранена"),
    ("Chinese", "场景已保存"),
    ("Japanese", "シーンを保存しました"),
    ("Korean", "장면이 저장되었습니다"),
    ("Arabic", "تم حفظ المشهد"),
    ("Hebrew", "הסצנה נשמרה"),
    ("Emoji", "🐦🔨🎮✅"),
];

const ASSETS: [[&str; 3]; 4] = [
    ["fast_creature", "Template", "35 KB"],
    ["creature_skin", "Material", "2 KB"],
    ["forest_day.ogg", "Sound", "1.4 MB"],
    ["island.bsn", "Scene", "86 KB"],
];

/// The rows of the table.
pub(super) struct Assets;

impl TableDelegate for Assets {
    fn columns_count(&self, _: &App) -> usize {
        3
    }

    fn rows_count(&self, _: &App) -> usize {
        ASSETS.len()
    }

    fn column(&self, column: usize, cx: &App) -> Column {
        let name = ["Name", "Kind", "Size"].get(column).copied().unwrap_or("");
        Column::new(name, name).width(scaled(118., cx))
    }

    fn render_td(
        &mut self,
        row: usize,
        column: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let cell = ASSETS.get(row).and_then(|row| row.get(column));
        text(cell.copied().unwrap_or("")).text_normal()
    }
}

impl Gallery {
    pub(super) fn rows(&self, cx: &App) -> Div {
        let rows = tree(&self.tree, |index, entry, _, _, cx| {
            let icon = if entry.is_folder() {
                IconName::Folder
            } else {
                IconName::File
            };
            let depth = [0.5, 1.4, 2.3].get(entry.depth()).copied().unwrap_or(3.2);
            ListItem::new(index)
                .text_normal()
                .py_0p5()
                .ps(rems(depth), cx)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .child(Icon::new(icon).small().text_color(cx.theme().link))
                        .child(entry.item().label.clone())
                        .child(
                            text("12")
                                .text_small()
                                .text_color(cx.theme().muted_foreground),
                        ),
                )
        });
        card("Scene tree", cx).child(div().h(rems(11.)).child(rows))
    }

    pub(super) fn assets(&self, cx: &App) -> Div {
        // A table takes the height of its rows in pixels, so it gets one that follows the text.
        let height = scaled(26., cx);
        card("Table", cx).child(
            div().h(rems(10.)).text_normal().child(
                DataTable::new(&self.table)
                    .with_size(Size::Size(height))
                    .header_row_height(height),
            ),
        )
    }

    pub(super) fn commands(&self, cx: &App) -> Div {
        card("Menu", cx).child(self.menu.clone())
    }
}

pub(super) fn messages(cx: &App) -> Div {
    card("Messages", cx)
        .child(Alert::info("info", "Bevy 0.20.2 is ready to try."))
        .child(Alert::success("success", "The 24 tests passed."))
        .child(Alert::warning(
            "warning",
            "slow_creature has no path to its food.",
        ))
        .child(
            Alert::error("error", "energy.rs has an error on line 29.")
                .title("The game cannot be built"),
        )
        .child(Progress::new("progress").value(60.))
        .child(
            row()
                .child(Spinner::new())
                .child("Compiling bevy_render, 212 of 480"),
        )
        .child(
            Empty::new().header(
                EmptyHeader::new()
                    .title(EmptyTitle::new().child("No sounds yet"))
                    .description(EmptyDescription::new().child("Drop a file here to add one.")),
            ),
        )
}

pub(super) fn facts(cx: &App) -> Div {
    // The smallest labels of GPUI Kit are below 12 pixels, so each of them gets our size.
    card("Labels", cx)
        .child(
            row()
                .child(Tag::primary().text_small().child("New"))
                .child(Tag::secondary().text_small().child("Rust"))
                .child(Tag::success().text_small().child("Passed"))
                .child(Tag::warning().text_small().child("Slow"))
                .child(Tag::danger().text_small().child("Failed"))
                .child(Tag::info().text_small().child("Draft"))
                .child(Badge::new().dot().child(Icon::new(IconName::Bell))),
        )
        .child(
            row()
                .child(Kbd::label("⌘K").text_small())
                .child(Kbd::label("Ctrl+Shift+P").outline().text_small()),
        )
        .child(
            Breadcrumb::new()
                .child("assets")
                .child("creatures")
                .child("textures"),
        )
        .child(
            DescriptionList::new()
                .columns(1)
                .bordered(false)
                .label_width(rems(6.))
                .item("Position", "1.10, 2.31, 5.40", 1)
                .item("Is seen", "Yes", 1),
        )
        .child(text("Normal text of 13 pixels"))
        .child(
            text("Small text of 12 pixels")
                .text_small()
                .text_color(cx.theme().muted_foreground),
        )
}

pub(super) fn code(cx: &App) -> Div {
    let lines: [&[(&str, &str)]; 6] = [
        &[("comment", "/// Moving fast costs more.")],
        &[
            ("keyword", "pub fn "),
            ("function", "use_energy"),
            ("variable", "(time: "),
            ("type", "Res"),
            ("operator", "<"),
            ("type", "Time"),
            ("operator", ">) {"),
        ],
        &[
            ("keyword", "    const "),
            ("constant", "COST"),
            ("variable", ": "),
            ("type", "f32"),
            ("operator", " = "),
            ("number", "0.18"),
            ("punctuation", ";"),
        ],
        &[
            ("variable", "    energy.now -= genes.speed * "),
            ("constant", "COST"),
            ("punctuation", ";"),
        ],
        &[
            ("keyword", "    let "),
            ("variable", "name = "),
            ("string", "\"Kestrel != 41\""),
            ("punctuation", ";"),
        ],
        &[("punctuation", "}")],
    ];
    let style = &cx.theme().highlight_theme.style;
    let code = lines.into_iter().map(|line| {
        h_flex().children(line.iter().map(|(name, part)| {
            let colour = style.syntax.style(name).and_then(|style| style.color);
            text(*part)
                .whitespace_nowrap()
                .text_color(colour.unwrap_or(cx.theme().foreground))
        }))
    });
    card("Code", cx).child(
        v_flex()
            .p_2()
            .overflow_hidden()
            .bg(style.editor_background.unwrap_or(cx.theme().background))
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(cx.theme().mono_font_size)
            .children(code),
    )
}

pub(super) fn languages(cx: &App) -> Div {
    const NAME: Rems = rems(6.);
    card("Languages", cx).children(LANGUAGES.map(|(name, words)| {
        h_flex()
            .child(
                text(name)
                    .w(NAME)
                    .flex_shrink_0()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(text(words).w(rems(10.)).flex_shrink_0())
            .child(
                text(words)
                    .font_family(cx.theme().mono_font_family.clone())
                    .whitespace_nowrap(),
            )
    }))
}

pub(super) fn status(cx: &App) -> StatusBar {
    StatusBar::new()
        .text_small()
        .left(SharedString::from("Saved 2 min ago"))
        .right(
            h_flex()
                .gap_2()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .small()
                        .text_color(cx.theme().warning),
                )
                .child("1 warning"),
        )
}
