// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands in the panel when there are no files to see, and when one can be missing.

use std::sync::atomic::Ordering;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window,
};
use wrensmith_project::assets::AssetKind;
use wrensmith_project::scenes::FileKind;

use super::AssetsPanel;
use super::stock::{Folder, Stock, TOP, Wish};
use crate::language::Text;
use crate::pieces::{button, mark, muted, text};
use crate::scenes::add::about;
use crate::scenes::look::Missing;

/// What can help when nothing is found, and only that.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Helps {
    all_folders: bool,
    all_kinds: bool,
}

impl Helps {
    pub(super) fn with(stock: &Stock, at: &str, wish: &Wish) -> Self {
        let every = Wish {
            kind: None,
            ..wish.clone()
        };
        Self {
            all_folders: at != TOP && !stock.shown(TOP, wish).is_empty(),
            all_kinds: wish.kind.is_some() && !stock.shown(at, &every).is_empty(),
        }
    }
}

/// Says how many files are in a folder, as far as a look knows it. Nothing for a folder that nobody could open.
pub(super) fn how_many(folder: &Folder, missing: Option<Missing>) -> Option<SharedString> {
    let count = folder.count.to_string();
    let values = [("count", count.as_str())];
    Some(match missing {
        _ if folder.is_closed || folder.is_link => return None,
        Some(Missing::TooMuch) if folder.is_partial => Text::new("assets.more_than").with(&values),
        Some(Missing::TookTooLong { .. }) if folder.is_partial => {
            Text::new("assets.at_least").with(&values)
        }
        _ => count.into(),
    })
}

/// Says what a folder is and how much is in it, in the list.
pub(super) fn kind_of(folder: &Folder, missing: Option<Missing>) -> SharedString {
    let count = folder.count.to_string();
    let values = [("count", count.as_str())];
    match missing {
        _ if folder.is_closed => Text::new("assets.is.folder").into(),
        _ if folder.is_link => Text::new("assets.is.link").into(),
        Some(Missing::TooMuch) if folder.is_partial => {
            Text::new("assets.is.folder_more").with(&values)
        }
        Some(Missing::TookTooLong { .. }) if folder.is_partial => {
            Text::new("assets.is.folder_least").with(&values)
        }
        _ => {
            let count = u64::try_from(folder.count).unwrap_or(u64::MAX);
            Text::new("assets.is.folder_with").count(count, &[])
        }
    }
}

/// Says the name of a folder and how much is in it, for a screen reader.
pub(super) fn says_folder(folder: &Folder, missing: Option<Missing>) -> SharedString {
    let (name, count) = (folder.name.as_ref(), folder.count.to_string());
    let values = [("name", name), ("count", &count)];
    match missing {
        _ if folder.is_closed => Text::new("assets.folder_closed").with(&values),
        _ if folder.is_link => Text::new("assets.folder_link").with(&values),
        Some(Missing::TooMuch) if folder.is_partial => {
            Text::new("assets.folder_more").with(&values)
        }
        Some(Missing::TookTooLong { .. }) if folder.is_partial => {
            Text::new("assets.folder_least").with(&values)
        }
        _ => {
            let count = u64::try_from(folder.count).unwrap_or(u64::MAX);
            Text::new("assets.folder").count(count, &[("name", name)])
        }
    }
}

/// Says that nothing of this kind is found.
fn none_with(kind: Option<AssetKind>) -> Text {
    match kind {
        None => Text::new("assets.none_with.any"),
        Some(AssetKind::Scene) => Text::new("assets.none_with.scene"),
        Some(AssetKind::Read(FileKind::Model)) => Text::new("assets.none_with.model"),
        Some(AssetKind::Read(FileKind::Picture)) => Text::new("assets.none_with.picture"),
        Some(AssetKind::Read(FileKind::Sound)) => Text::new("assets.none_with.sound"),
        Some(AssetKind::Read(FileKind::Font)) => Text::new("assets.none_with.font"),
        Some(_) => Text::new("assets.none_with.unknown"),
    }
}

fn none_of(kind: AssetKind) -> Text {
    match kind {
        AssetKind::Scene => Text::new("assets.none_of.scenes"),
        AssetKind::Read(FileKind::Model) => Text::new("assets.none_of.models"),
        AssetKind::Read(FileKind::Picture) => Text::new("assets.none_of.pictures"),
        AssetKind::Read(FileKind::Sound) => Text::new("assets.none_of.sounds"),
        AssetKind::Read(FileKind::Font) => Text::new("assets.none_of.fonts"),
        _ => Text::new("assets.none_of.others"),
    }
}

impl AssetsPanel {
    /// What stands there before the first look, or while the person does not trust the project.
    pub(super) fn without_files(&self, cx: &App) -> AnyElement {
        if self.game.is_none() {
            let title = Text::new("build.title.not_trusted");
            let what = Text::new("assets.not_trusted");
            return nothing(title.into(), Some(what), Vec::new(), cx);
        }
        h_flex()
            .id("assets-loading")
            .test_support()
            .flex_row_dir(cx)
            .size_full()
            .justify_center()
            .gap_2()
            .p_3()
            .child(Spinner::new().small())
            .child(muted("what", Text::new("assets.looks"), cx))
            .into_any_element()
    }

    /// What stands in the place of the files when there are none.
    pub(super) fn no_files(&self, stock: &Stock, cx: &Context<Self>) -> AnyElement {
        if stock.is_empty() {
            let title = Text::new("assets.none.title");
            let what = Text::new("assets.none.text");
            return nothing(title.into(), Some(what), Vec::new(), cx);
        }
        // While nobody can read the top folder, no other one is known.
        let top = || stock.folder(TOP).filter(|top| top.is_closed);
        let folder = stock.folder(&self.view.folder).or_else(top);
        if folder.is_some_and(|folder| folder.is_closed) {
            let title = Text::new("assets.closed.title");
            let what = Text::new("assets.closed.text");
            return nothing(title.into(), Some(what), vec![self.look_again(cx)], cx);
        }
        if folder.is_some_and(|folder| folder.is_link) {
            let title = Text::new("assets.link.title");
            let what = Text::new("assets.link.text");
            return nothing(title.into(), Some(what), Vec::new(), cx);
        }
        if !self.wish.is_search() {
            let title = Text::new("assets.empty_folder");
            return nothing(title.into(), None, Vec::new(), cx);
        }
        let folder = folder.map_or_default(|folder| folder.name.clone());
        let words = self.wish.words.trim();
        let title = match self.wish.kind {
            Some(kind) if words.is_empty() => none_of(kind).with(&[("folder", &folder)]),
            kind => none_with(kind).with(&[("folder", &folder), ("words", words)]),
        };
        let folders = self.helps.all_folders.then(|| {
            button("all-folders", Text::new("assets.all_folders"))
                .on_click(cx.listener(|this, _, window, cx| this.search_everywhere(window, cx)))
        });
        let kinds = self.helps.all_kinds.then(|| {
            button("all-kinds", Text::new("assets.all_kinds")).on_click(cx.listener(
                |this, _, window, cx| {
                    this.wish.kind = None;
                    this.fill(cx);
                    this.on_files.focus(window, cx);
                },
            ))
        });
        let helps = folders.into_iter().chain(kinds).collect();
        nothing(title, None, helps, cx)
    }

    fn search_everywhere(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = std::mem::take(&mut self.wish.words);
        self.go(TOP, window, cx);
        self.wish.words.clone_from(&words);
        self.search
            .update(cx, |search, cx| search.set_value(words, window, cx));
        self.fill(cx);
        self.on_files.focus(window, cx);
    }

    fn look_again(&self, cx: &Context<Self>) -> Button {
        button("look-again", Text::new("opening.look_again"))
            .loading(self.waits)
            .on_click(cx.listener(|this, _, window, cx| {
                this.asked.fetch_add(1, Ordering::Relaxed);
                this.waits = true;
                this.look_at_once();
                this.news = Text::new("assets.looks").into();
                // This button goes, and the person goes on with the files.
                this.on_files.focus(window, cx);
                cx.notify();
            }))
    }

    /// Says over the bottom that a file can be missing, and why. What was found can be used meanwhile.
    pub(super) fn what_is_missing(&self, stock: &Stock, cx: &Context<Self>) -> Option<AnyElement> {
        let missing = stock.missing?;
        // Only then more time can help.
        let again = matches!(missing, Missing::TookTooLong { .. }).then(|| self.look_again(cx));
        let line = h_flex()
            .id("assets-incomplete")
            .test_support()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().warning.opacity(0.1))
            .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
            .child(text("what", about(Some(missing))).flex_1().min_w_0())
            .children(again);
        Some(line.into_any_element())
    }
}

/// Words in the middle of the panel, with what can help.
fn nothing(title: SharedString, what: Option<Text>, helps: Vec<Button>, cx: &App) -> AnyElement {
    let helps = (!helps.is_empty()).then(|| {
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .justify_center()
            .gap_2()
            .pt_1()
            .children(helps)
    });
    v_flex()
        .id("no-files")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .child(
            v_flex()
                .w_full()
                .my_auto()
                .items_center()
                .text_center()
                .gap_1()
                .p_3()
                .child(text("title", title).font_semibold())
                .children(what.map(|what| muted("what", what, cx)))
                .children(helps),
        )
        .into_any_element()
}
