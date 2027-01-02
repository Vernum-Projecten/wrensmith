// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folders as a tree. The `Tree` of GPUI Kit draws the rows that are seen, and has the keys.

use std::collections::BTreeSet;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::tree::{TreeEntry, TreeItem, tree};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex};
use gpui_kit::{
    AnyElement, App, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Window, div, rems,
};

use super::AssetsPanel;
use super::states::{how_many, says_folder};
use super::stock::{Item, Stock, TOP};
use crate::kinds::Kind;
use crate::pieces::beside_words;
use crate::theme::{TextSizes, scaled};

/// What the rows were made from.
pub(super) type Rows = (Arc<Stock>, BTreeSet<String>);

impl AssetsPanel {
    /// Gives the folders to the tree, and chooses the one that is shown.
    pub(super) fn fill_the_tree(&mut self, cx: &mut Context<Self>) {
        let Some(stock) = self.stock.clone() else {
            return;
        };
        let open = &self.view.open;
        let is_same = |(of, was_open): &Rows| Arc::ptr_eq(of, &stock) && was_open == open;
        let items = (!self.rows.as_ref().is_some_and(is_same))
            .then(|| vec![item(&stock, &TOP.into(), open)]);
        if items.is_some() {
            self.rows = Some((stock, open.clone()));
        }
        let folder = SharedString::from(&self.view.folder);
        self.tree.update(cx, |tree, cx| {
            if let Some(items) = items {
                tree.set_items(items, cx);
            }
            let place = tree.index_of(&folder);
            if tree.selected_index() != place {
                tree.set_selected_index(place, cx);
                if let Some(place) = place {
                    tree.scroll_to_item(place, ScrollStrategy::Nearest);
                }
            }
        });
    }

    /// Follows the keys in the tree.
    pub(super) fn hear_of_the_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self
            .tree
            .read(cx)
            .selected_item()
            .map(|item| item.id.clone());
        if let Some(folder) = chosen
            && folder != self.view.folder
        {
            self.go(&folder, window, cx);
        }
    }

    fn turn(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.view.open.remove(folder) {
            self.view.open.insert(folder.to_owned());
        }
        self.fill_the_tree(cx);
        self.keep(cx);
        cx.notify();
    }

    pub(super) fn folders(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (this, menus) = (cx.entity(), cx.weak_entity());
        let rows = tree(&self.tree, move |_, entry, _, _, cx| row(&this, entry, cx)).context_menu(
            move |_, entry, menu, _, cx| {
                let folder = Item::Folder(entry.item().id.clone());
                match menus.upgrade() {
                    Some(this) => this.read(cx).menu(&folder, menu, this.downgrade(), cx),
                    None => menu,
                }
            },
        );
        div()
            .id("asset-folders")
            .test_support()
            .flex_shrink_0()
            .w(scaled(210., cx))
            .h_full()
            .min_h_0()
            .child(rows)
    }
}

/// Makes a folder with everything below it.
fn item(stock: &Stock, path: &SharedString, open: &BTreeSet<String>) -> TreeItem {
    let folder = stock.folder(path);
    let label = folder.map_or_default(|folder| says_folder(folder, stock.missing));
    let inside = folder.into_iter().flat_map(|folder| &folder.folders);
    let inside = inside.map(|path| item(stock, path, open));
    TreeItem::new(path.clone(), label)
        .children(inside)
        .expanded(open.contains(path.as_ref()))
}

fn row(panel: &Entity<AssetsPanel>, entry: &TreeEntry, cx: &App) -> ListItem {
    let path = entry.item().id.clone();
    let stock = panel.read(cx).stock.as_ref();
    let folder = stock.and_then(|stock| Some((stock.folder(&path)?, stock.missing)));
    let name = folder.map_or_default(|(folder, _)| folder.name.clone());
    let count = folder.and_then(|(folder, missing)| how_many(folder, missing));
    let theme = cx.theme();
    let depth = u16::try_from(entry.depth()).unwrap_or(u16::MAX);
    let folder_icon = if path == TOP {
        Kind::Assets
    } else {
        Kind::Folder
    };
    let folder_icon = folder_icon.icon(cx);
    let content = h_flex()
        .flex_row_dir(cx)
        .w_full()
        .min_w_0()
        .h(rems(1.8125))
        .px_2()
        .gap_1p5()
        .text_normal()
        .child(div().flex_shrink_0().w(rems(f32::from(depth))))
        .child(arrow(panel, entry))
        .child(beside_words(folder_icon))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(
            div()
                .text_small()
                .text_color(theme.muted_foreground)
                .children(count),
        )
        // The scroll bar lies over the end of a row.
        .child(div().flex_shrink_0().w_1());
    let panel = panel.clone();
    ListItem::new(path.clone())
        .p_0()
        // Only the arrow opens a row. Without this the tree would do it too.
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            panel.update(cx, |panel, cx| {
                panel.go(&path, window, cx);
                panel.tree.read(cx).focus_handle(cx).focus(window, cx);
            });
        })
        .child(content)
}

/// Makes the arrow of a folder that has others in it, or its room.
fn arrow(panel: &Entity<AssetsPanel>, entry: &TreeEntry) -> AnyElement {
    let room = div().flex_shrink_0().size(rems(0.875));
    if !entry.is_folder() {
        return room.into_any_element();
    }
    let icon = if entry.is_expanded() {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    let (panel, folder) = (panel.clone(), entry.item().id.clone());
    room.id("arrow")
        .test_support()
        .child(Icon::new(icon).xsmall())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            panel.update(cx, |panel, cx| panel.turn(&folder, cx));
        })
        .into_any_element()
}
