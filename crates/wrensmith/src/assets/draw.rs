// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One file as a picture, as a row of the list, or as a name among many.

use std::time::SystemTime;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::{ActiveTheme, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div,
};
use wrensmith_project::scenes::PictureSize;

use super::AssetsPanel;
use super::files::{CHANGED, KIND, SIZE};
use super::states::{how_many, kind_of};
use super::stock::{Item, Stock, TOP};
use crate::kinds::Kind;
use crate::language::Text;
use crate::moments::{self, Words};
use crate::pieces::{beside_words, in_one_line, in_two_lines, size_of, tip, width_of};
use crate::theme::{TextSizes, scaled};

/// How wide and high a picture is, and how wide its place with the name, at a text size of 100%.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tile {
    picture: f32,
    pub(super) width: f32,
}

impl Tile {
    /// The room around a picture and its two lines of text.
    const AROUND: f32 = 48.;

    pub(super) const fn of(size: PictureSize) -> Self {
        let (picture, width) = match size {
            PictureSize::Small => (48., 116.),
            PictureSize::Large => (144., 176.),
            _ => (72., 116.),
        };
        Self { picture, width }
    }

    pub(super) const fn height(self) -> f32 {
        self.picture + Self::AROUND
    }
}

impl AssetsPanel {
    pub(super) fn as_picture(
        &self,
        part: Stateful<Div>,
        item: &Item,
        stock: &Stock,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let tile = self.tile(cx);
        let name = stock.name(item).cloned().unwrap_or_default();
        // The room beside the name, with the edge of the choice.
        let room = scaled(tile.width - 12., cx);
        let count = Self::count_in(item, stock);
        let fits = |part: &str| width_of(part, window) <= room;
        // What a folder has in it takes the second line.
        let lines = if count.is_some() {
            in_one_line(&name, &fits)
        } else {
            in_two_lines(&name, &fits)
        };
        let has_tip = self.wish.is_search() || lines.is_cut;
        part.w(scaled(tile.width, cx))
            .h(scaled(tile.height(), cx))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .px_1()
            .pt_1()
            .gap_1()
            .when(has_tip, |it| self.with_its_place(it, item, &name, stock))
            .child(
                h_flex()
                    .size(scaled(tile.picture, cx))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().muted)
                    .child(look(item, stock, cx).size(scaled(tile.picture * 0.46, cx))),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .line_clamp(2)
                    .text_ellipsis()
                    .line_height(scaled(16., cx))
                    .child(lines.text),
            )
            .children(count.map(|count| {
                div()
                    .id("count")
                    .test_support()
                    .text_small()
                    .line_height(scaled(16., cx))
                    .mt(scaled(-4., cx))
                    .text_color(cx.theme().muted_foreground)
                    .child(count)
            }))
    }

    /// Makes a name among many, with the ending of a longer one.
    pub(super) fn as_name(
        &self,
        part: Stateful<Div>,
        item: &Item,
        stock: &Stock,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let name = stock.name(item).cloned().unwrap_or_default();
        // The icon and the room around both.
        let room = self.width_of_a_place(cx) - scaled(40., cx);
        let line = in_one_line(&name, &|part| width_of(part, window) <= room);
        let has_tip = self.wish.is_search() || line.is_cut;
        part.w(self.width_of_a_place(cx))
            .h_full()
            .flex()
            .flex_row_dir(cx)
            .items_center()
            .px_2()
            .gap_2()
            .when(has_tip, |it| self.with_its_place(it, item, &name, stock))
            .child(beside_words(look(item, stock, cx)))
            .child(div().min_w_0().truncate().child(line.text))
    }

    /// Adds a tip with the whole name, and with the folder of something that a search found.
    fn with_its_place(
        &self,
        part: Stateful<Div>,
        item: &Item,
        name: &SharedString,
        stock: &Stock,
    ) -> Stateful<Div> {
        // The same name can stand in many folders.
        let folder = self.folder_of(item, stock);
        let says = folder.map_or_else(|| name.clone(), |folder| format!("{folder}/{name}").into());
        part.tooltip(move |window, cx| tip(says.clone()).build(window, cx))
    }

    /// Says how many files are in a folder.
    fn count_in(item: &Item, stock: &Stock) -> Option<SharedString> {
        match item {
            Item::Folder(path) => how_many(stock.folder(path)?, stock.missing),
            Item::Up | Item::File(_) => None,
        }
    }

    pub(super) fn as_row(
        &self,
        part: Stateful<Div>,
        item: &Item,
        stock: &Stock,
        cx: &App,
    ) -> Stateful<Div> {
        let icon = look(item, stock, cx);
        let muted = cx.theme().muted_foreground;
        let name = match item {
            // It says the folder that the person is in, as the way at the top does in a large panel.
            Item::Up => stock.folder(&self.view.folder).map(|it| it.name.clone()),
            _ => stock.name(item).cloned(),
        };
        let row = part
            .size_full()
            .flex()
            .flex_row_dir(cx)
            .items_center()
            .px_2()
            .gap_2()
            .child(beside_words(icon))
            .child(div().flex_1().min_w_0().truncate().children(name));
        let folder = self.folder_of(item, stock);
        if self.is_small(cx) {
            let end = folder.or_else(|| Self::count_in(item, stock));
            return row
                .children(end.map(|end| div().min_w_0().truncate().text_color(muted).child(end)));
        }
        let (facts, kind) = match item {
            Item::Up => (None, None),
            Item::Folder(path) => {
                let folder = stock.folder(path);
                let kind = folder.map(|folder| kind_of(folder, stock.missing));
                (folder.map(|folder| folder.facts), kind)
            }
            Item::File(place) => {
                let file = stock.file(*place);
                (
                    file.map(|file| file.facts),
                    file.map(|file| Kind::of_file(&file.path).of_a_file().into()),
                )
            }
        };
        let size = facts.and_then(|facts| facts.size).map(size_of);
        let changed = facts.and_then(|facts| facts.changed);
        let changed = changed.map(|changed| changed_at(changed, cx));
        let column = |width: f32, words: Option<SharedString>| {
            div()
                .flex_shrink_0()
                .w(scaled(width, cx))
                .truncate()
                .text_color(muted)
                .children(words)
        };
        // What a search found can be anywhere, and then that says more than the kind.
        let kind = folder.or(kind);
        let all = [&kind, &size, &changed].into_iter().flatten();
        let all = all.map(AsRef::as_ref).collect::<Vec<&str>>().join(", ");
        row.aria_description(all)
            .child(column(KIND, kind))
            .child(column(SIZE, size).text_right())
            .child(column(CHANGED, changed))
    }
}

/// Says when a file changed, such as "Today, 13:20".
fn changed_at(moment: SystemTime, cx: &App) -> SharedString {
    match moments::when_by_the_system(moment, SystemTime::now(), cx).words {
        Words::JustNow => Text::new("assets.changed.now").into(),
        Words::MinutesAgo(count) => Text::new("assets.changed.minutes").count(count, &[]),
        Words::Today(time) => Text::new("assets.changed.today").with(&[("time", &time)]),
        Words::Yesterday(_) => Text::new("assets.changed.yesterday").into(),
        Words::Day(day) => day.into(),
    }
}

fn look(item: &Item, stock: &Stock, cx: &App) -> Icon {
    let kind = match item {
        Item::Up => {
            return Icon::new(IconName::ArrowUp).text_color(cx.theme().muted_foreground);
        }
        Item::Folder(path) if path == TOP => Kind::Assets,
        Item::Folder(_) => Kind::Folder,
        Item::File(place) => {
            let file = stock.file(*place);
            file.map_or(Kind::File, |file| Kind::of_file(&file.path))
        }
    };
    kind.icon(cx)
}
