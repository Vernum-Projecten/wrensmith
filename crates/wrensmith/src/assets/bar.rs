// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The bar at the top of the panel.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::breadcrumb::{Breadcrumb, BreadcrumbItem};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, WeakEntity, Window, div,
};
use wrensmith_project::assets::AssetKind;
use wrensmith_project::scenes::{AssetsLook, AssetsView, PictureSize};

use super::AssetsPanel;
use super::commands::GoUp;
use super::files::from_the_field;
use super::stock::{self, KINDS, Order, TOP, Wish, words_of};
use crate::language::Text;
use crate::panels::Tools;
use crate::pieces::{Flat, WithIcon, WithTip, beside_words, button};
use crate::theme::scaled;

/// How the files can look, with what the menu calls it.
const LOOKS: [(AssetsLook, Text); 3] = [
    (AssetsLook::Pictures, Text::new("assets.pictures")),
    (AssetsLook::List, Text::new("assets.list")),
    (AssetsLook::Compact, Text::new("assets.compact")),
];

/// How large the pictures can be.
const SIZES: [(PictureSize, Text); 3] = [
    (PictureSize::Small, Text::new("assets.small")),
    (PictureSize::Medium, Text::new("assets.medium")),
    (PictureSize::Large, Text::new("assets.large")),
];

impl AssetsPanel {
    /// The bar at the top. A small panel has only the search field there, while somebody uses it.
    pub(super) fn bar(&self, is_small: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let search = Input::new(&self.search)
            .small()
            .prefix(beside_words(IconName::Search))
            .cleanable(true)
            .aria_label(self.asks());
        let search = from_the_field(div(), cx).child(search);
        let bar = h_flex()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .w_full()
            .p_1()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border);
        if is_small {
            return bar.child(search.flex_1().min_w_0());
        }
        let up = Button::new("folder-up")
            .flat(cx)
            .only_icon(IconName::CornerLeftUp)
            .accessibility_label(Text::new("assets.up"))
            .map(|up| {
                if self.view.folder == TOP {
                    up.off_because(Some(Text::new("assets.at_the_top")))
                } else {
                    up.with_tip_and_keys(Text::new("assets.up"), &GoUp, super::KEY_CONTEXT)
                }
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.go_up(window, cx);
                this.on_files.focus(window, cx);
            }));
        let this = cx.weak_entity();
        bar.child(up)
            .child(self.way_here(cx))
            .child(
                search
                    .flex_1()
                    .min_w(scaled(100., cx))
                    .max_w(scaled(220., cx)),
            )
            .child(self.kinds(this.clone(), cx))
            .child(self.views(this, cx))
    }

    /// The words in the empty search field, which name the folder.
    pub(super) fn asks(&self) -> SharedString {
        let stock = self.stock.as_ref();
        let folder = stock.and_then(|stock| stock.folder(&self.view.folder));
        let name = folder.map_or_default(|folder| folder.name.clone());
        Text::new("assets.search").with(&[("name", &name)])
    }

    /// The folders around this one. A click goes to one of them.
    fn way_here(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let here = self.view.folder.as_str();
        let way = std::iter::successors(Some(here), |path| stock::around(path));
        let mut way: Vec<_> = way.map(ToOwned::to_owned).collect();
        way.reverse();
        let items = way.into_iter().filter_map(|path| {
            let name = self.stock.as_ref()?.folder(&path)?.name.clone();
            let is_here = path == self.view.folder;
            let item = BreadcrumbItem::new(name).truncate();
            Some(if is_here {
                item
            } else {
                item.on_click(cx.listener(move |this, _, window, cx| {
                    this.go(&path, window, cx);
                    this.on_files.focus(window, cx);
                }))
            })
        });
        div()
            .flex_1()
            .min_w(scaled(60., cx))
            .overflow_hidden()
            .child(Breadcrumb::new().id("asset-way").children(items))
    }

    fn kinds(&self, this: WeakEntity<Self>, cx: &App) -> impl IntoElement + use<> {
        let now = self.wish.kind;
        let name = SharedString::from(name_of(now));
        button("asset-kind", name.clone())
            .flat(cx)
            .small()
            .accessibility_label(Text::new("assets.kind.says").with(&[("kind", &name)]))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| kinds_in(menu, now, &this))
    }

    /// The button for how the files look and in which order they stand.
    fn views(&self, this: WeakEntity<Self>, cx: &App) -> impl IntoElement + use<> {
        let (look, size, wish) = (self.view.look, self.view.size, self.wish.clone());
        button("asset-look", Text::new("assets.view"))
            .flat(cx)
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, window, cx| {
                let menu = looks_in(menu, look, &this).separator();
                // Only pictures have a size.
                let has_size = look == AssetsLook::Pictures;
                let menu = sizes_in(menu, size, has_size, &this).separator();
                let (wish, this) = (wish.clone(), this.clone());
                let name = Text::new("assets.view_order");
                menu.submenu(name, window, cx, move |menu, _, _| {
                    orders_in(menu, &wish, &this)
                })
            })
    }

    /// Shows the search field of a small panel, which goes again when it is empty and somebody leaves it.
    pub(super) fn ask_for_a_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.has_field = true;
        self.search.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn keep_the_choice_in_sight(&self, cx: &App) {
        if let Some((_, place)) = self.chosen {
            self.scroll_to(place, cx);
        }
    }
}

const fn name_of(kind: Option<AssetKind>) -> Text {
    match kind {
        None => Text::new("assets.kind.all"),
        Some(kind) => words_of(kind),
    }
}

fn kinds_in(menu: PopupMenu, now: Option<AssetKind>, this: &WeakEntity<AssetsPanel>) -> PopupMenu {
    let kinds = std::iter::once(None).chain(KINDS.into_iter().map(Some));
    kinds.fold(menu, |menu, kind| {
        let this = this.clone();
        let item = PopupMenuItem::new(name_of(kind)).checked(kind == now);
        menu.item(item.on_click(move |_, _, cx| {
            // Fails when the panel is gone.
            drop(this.update(cx, |this, cx| {
                this.wish.kind = kind;
                this.fill(cx);
                this.scroll_to_the_start();
                this.say_how_many();
            }));
        }))
    })
}

fn looks_in(menu: PopupMenu, now: AssetsLook, this: &WeakEntity<AssetsPanel>) -> PopupMenu {
    LOOKS.into_iter().fold(menu, |menu, (look, name)| {
        let item = PopupMenuItem::new(name).checked(look == now);
        menu.item(shows(item, this, move |view| view.look = look))
    })
}

fn sizes_in(
    menu: PopupMenu,
    now: PictureSize,
    can_change: bool,
    this: &WeakEntity<AssetsPanel>,
) -> PopupMenu {
    SIZES.into_iter().fold(menu, |menu, (size, name)| {
        let item = PopupMenuItem::new(name).checked(size == now);
        let item = item.disabled(!can_change);
        menu.item(shows(item, this, move |view| view.size = size))
    })
}

/// Lets an item change how the files look. The person keeps the chosen file in sight.
fn shows(
    item: PopupMenuItem,
    this: &WeakEntity<AssetsPanel>,
    change: impl Fn(&mut AssetsView) + 'static,
) -> PopupMenuItem {
    let this = this.clone();
    item.on_click(move |_, _, cx| {
        // Fails when the panel is gone.
        drop(this.update(cx, |this, cx| {
            change(&mut this.view);
            this.keep(cx);
            this.keep_the_choice_in_sight(cx);
            cx.notify();
        }));
    })
}

/// What the files are sorted by, and then from which end.
fn orders_in(menu: PopupMenu, wish: &Wish, this: &WeakEntity<AssetsPanel>) -> PopupMenu {
    let (now, is_turned) = (wish.order, wish.is_turned);
    let item = |menu: PopupMenu, name: Text, order: Order, turned: bool, is_on: bool| {
        let this = this.clone();
        let item = PopupMenuItem::new(name).checked(is_on);
        menu.item(item.on_click(move |_, _, cx| {
            // Fails when the panel is gone.
            drop(this.update(cx, |this, cx| this.put_in_order(order, turned, cx)));
        }))
    };
    let menu = Order::ALL.into_iter().fold(menu, |menu, order| {
        let turned = order == now && is_turned;
        item(menu, order.title(), order, turned, order == now)
    });
    let ends = [false, true].into_iter().zip(now.ends());
    ends.fold(menu.separator(), |menu, (turned, name)| {
        item(menu, name, now, turned, turned == is_turned)
    })
}

/// What stands beside the title of a small panel: a button for the search, and the types and orders in one menu.
struct Beside {
    panel: WeakEntity<AssetsPanel>,
    _follows: Subscription,
}

pub(super) fn beside_the_title(panel: &Entity<AssetsPanel>, cx: &mut App) -> Tools {
    let beside = cx.new(|cx| Beside {
        panel: panel.downgrade(),
        _follows: cx.observe(panel, |_, _, cx| cx.notify()),
    });
    let panel = panel.downgrade();
    Tools {
        view: beside.into(),
        is_needed: Rc::new(move |cx| {
            let panel = panel.upgrade();
            panel.is_some_and(|panel| {
                let panel = panel.read(cx);
                panel.stock.is_some() && panel.is_small(cx)
            })
        }),
    }
}

impl Render for Beside {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = h_flex().flex_row_dir(cx);
        let Some(panel) = self.panel.upgrade() else {
            return row;
        };
        let (asks, wish) = {
            let panel = panel.read(cx);
            (panel.asks(), panel.wish.clone())
        };
        let search = Button::new("find-asset")
            .flat(cx)
            .only_icon(IconName::Search)
            .accessibility_label(asks.clone())
            .with_tip(asks)
            .on_click(move |_, window, cx| {
                panel.update(cx, |panel, cx| panel.ask_for_a_search(window, cx));
            });
        let this = self.panel.clone();
        let view = button("asset-view", Text::new("assets.view"))
            .flat(cx)
            // With large text the title beside it needs the room.
            .xsmall()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let menu = menu.item(PopupMenuItem::label(Text::new("assets.view_kinds")));
                let menu = kinds_in(menu, wish.kind, &this).separator();
                let menu = menu.item(PopupMenuItem::label(Text::new("assets.view_order")));
                orders_in(menu, &wish, &this)
            });
        row.child(search).child(view)
    }
}
