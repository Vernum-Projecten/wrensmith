// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files of a folder as pictures or as a list, and the keys there. Only the rows in sight are drawn.

use std::ops::Range;
use std::time::SystemTime;

use gpui_kit::assets::IconName;
use gpui_kit::base::{ElementExt, LayoutDirection, LogicalStyledExt, TestSupportExt};
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, Focusable, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Pixels, Role, ScrollStrategy, SharedString, Stateful,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, uniform_list,
};
use wrensmith_project::assets::AssetKind;
use wrensmith_project::scenes::{ASSETS, FileKind};

use super::AssetsPanel;
use super::states::{how_many, kind_of, says_folder};
use super::stock::{Item, Order, Stock, TOP, for_the_screen, icon_of, is_of_blender, word_of};
use crate::language::Text;
use crate::messages;
use crate::moments::{self, Words};
use crate::pieces::{in_two_lines, size_of, text, tip, under_the_mouse, width_of};
use crate::scenes::manage;
use crate::theme::{TextSizes, scaled};

/// How wide and high a picture with its name is, and how high a row of the list, at a text size of 100%.
const PICTURE: f32 = 112.;
const ROW: f32 = 29.;

/// How wide the parts of a row are behind the name.
const KIND: f32 = 120.;
const SIZE: f32 = 60.;
const CHANGED: f32 = 112.;

/// The rows that a page key goes on.
const PAGE: usize = 5;

impl AssetsPanel {
    fn columns(&self, cx: &App) -> usize {
        if self.is_list(cx) {
            return 1;
        }
        let fit = (self.width_of_files / scaled(PICTURE, cx)).floor();
        // A window is never so wide that the number does not fit.
        (1..100_u16)
            .take_while(|columns| f32::from(*columns) <= fit)
            .last()
            .map_or(1, usize::from)
    }

    fn height_of_a_row(&self, cx: &App) -> Pixels {
        scaled(if self.is_list(cx) { ROW } else { PICTURE }, cx)
    }

    pub(super) fn files(&self, stock: &Stock, window: &Window, cx: &Context<Self>) -> AnyElement {
        let own = cx.weak_entity();
        let measure = move |bounds: gpui_kit::Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let width = bounds.size.width;
            // Fails when the panel is gone.
            let is_new = own.read_with(cx, |this, _| this.width_of_files != width);
            if is_new.unwrap_or(false) {
                let own = own.clone();
                window.defer(cx, move |_, cx| {
                    drop(own.update(cx, |this, cx| {
                        this.width_of_files = width;
                        cx.notify();
                    }));
                });
            }
        };
        let rows = self.shown.len().div_ceil(self.columns(cx));
        let draw = cx.processor(|this: &mut Self, range: Range<usize>, window, cx| {
            range
                .map(|row| this.row_of_files(row, window, cx))
                .collect()
        });
        let is_empty = self.how_many() == 0;
        // The way up stays over the words that say why there is nothing else.
        let only_up = is_empty && !self.shown.is_empty();
        let has_focus = self.on_files.is_focused(window);
        let list = div()
            .id("assets")
            .test_support()
            .role(Role::ListBox)
            .aria_label(Text::new("assets.files"))
            .track_focus(&self.on_files)
            .relative()
            .size_full()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().transparent)
            .when(has_focus, |it| {
                it.focus_visible(|style| style.border_color(cx.theme().ring))
            })
            .on_key_down(cx.listener(Self::hear_a_key))
            // A click beside the files chooses none of them.
            .on_click(cx.listener(|this, event, window, cx| {
                // GPUI makes a click of the enter key too.
                if matches!(event, ClickEvent::Keyboard(_)) {
                    return;
                }
                this.chosen = None;
                this.look_where_it_is_used(cx);
                this.on_files.focus(window, cx);
                cx.notify();
            }))
            .on_prepaint(measure)
            .when(is_empty, |it| {
                let up = only_up.then(|| self.row_of_files(0, window, cx));
                let words = div().flex_1().min_h_0().child(self.no_files(stock, cx));
                it.child(v_flex().size_full().children(up).child(words))
            })
            .when(!is_empty, |it| {
                it.child(
                    uniform_list("files", rows, draw)
                        .size_full()
                        .track_scroll(&self.scroll),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.scroll)),
                )
            });
        let menus = cx.weak_entity();
        let list = list.context_menu(move |menu, _, cx| match menus.upgrade() {
            Some(panel) => {
                let this = panel.read(cx);
                // A click beside the files is about the folder itself.
                let folder = Item::Folder(this.view.folder.clone().into());
                let item = this.chosen_item().unwrap_or(&folder);
                this.menu(item, menu, panel.downgrade(), cx)
            }
            None => menu,
        });
        let has_titles = self.is_list(cx) && !self.is_small(cx) && !is_empty;
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .p_1()
            .children(has_titles.then(|| self.titles(cx)))
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }

    /// The titles over the list. A click sorts by one, and the next click turns the order.
    fn titles(&self, cx: &Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let title = |order: Order, width: Option<f32>| {
            let is_now = self.wish.order == order;
            // The largest and the newest stand first.
            let goes_up = self.wish.is_turned == matches!(order, Order::Size | Order::Changed);
            let arrow = if goes_up {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            };
            let name = order.title();
            h_flex()
                .id(order.id())
                .test_support()
                .role(Role::ColumnHeader)
                .aria_label(name)
                .flex_row_dir(cx)
                .gap_1()
                .map(|it| match width {
                    Some(width) => it.flex_shrink_0().w(scaled(width, cx)),
                    None => it.flex_1().min_w_0(),
                })
                .when(order == Order::Size, Styled::justify_end)
                .child(SharedString::from(name))
                // It has its room from the start, so that no title moves.
                .child(Icon::new(arrow).xsmall().when(!is_now, Styled::invisible))
                .on_click(cx.listener(move |this, _, _, cx| this.sort_by(order, cx)))
        };
        h_flex()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .w_full()
            .h(scaled(ROW, cx))
            .px_2()
            .gap_2()
            .text_normal()
            .text_color(muted)
            .border_b_1()
            .border_color(cx.theme().border)
            // As wide as the icon of a row.
            .child(div().flex_shrink_0().size_3p5())
            .child(title(Order::Name, None))
            .child(title(Order::Kind, Some(KIND)))
            .child(title(Order::Size, Some(SIZE)))
            .child(title(Order::Changed, Some(CHANGED)))
    }

    /// Sorts by this, or turns the order around.
    fn sort_by(&mut self, order: Order, cx: &mut Context<Self>) {
        let is_turned = self.wish.order == order && !self.wish.is_turned;
        self.put_in_order(order, is_turned, cx);
    }

    pub(super) fn put_in_order(&mut self, order: Order, is_turned: bool, cx: &mut Context<Self>) {
        (self.wish.order, self.wish.is_turned) = (order, is_turned);
        self.fill(cx);
        self.scroll_to_the_start();
    }

    fn row_of_files(&self, row: usize, window: &Window, cx: &Context<Self>) -> Div {
        let columns = self.columns(cx);
        let first = row.saturating_mul(columns);
        let places = first..first.saturating_add(columns).min(self.shown.len());
        let files = places.filter_map(|place| {
            let item = self.shown.get(place)?;
            let stock = self.stock.as_ref()?;
            let part = self.part(place, item, stock, cx)?;
            let part = if self.is_list(cx) {
                self.as_row(part, item, stock, cx)
            } else {
                self.as_picture(part, item, stock, window, cx)
            };
            Some(part.test_support())
        });
        h_flex()
            .flex_row_dir(cx)
            .w_full()
            .h(self.height_of_a_row(cx))
            .children(files)
    }

    /// What a picture and a row have in common.
    fn part(
        &self,
        place: usize,
        item: &Item,
        stock: &Stock,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let says = match item {
            Item::Up => Text::new("assets.up").into(),
            Item::Folder(path) => says_folder(stock.folder(path)?, stock.missing),
            Item::File(place) => stock.file(*place)?.name.clone(),
        };
        let chosen = self.chosen.as_ref();
        let is_chosen = chosen.is_some_and(|(_, chosen)| *chosen == place);
        let theme = cx.theme();
        let key = stock.key(item);
        let (clicked, right) = (key.clone(), key.clone());
        Some(
            div()
                .id(key)
                .role(Role::ListBoxOption)
                .aria_label(says)
                .aria_selected(is_chosen)
                .aria_position_in_set(place.saturating_add(1))
                .aria_size_of_set(self.shown.len())
                .when(
                    is_chosen,
                    StatefulInteractiveElement::aria_active_descendant,
                )
                .rounded(theme.radius)
                .text_normal()
                .when(is_chosen, |it| it.bg(theme.list_active))
                .when(!is_chosen, |it| {
                    it.hover(|style| style.bg(under_the_mouse(cx)))
                })
                .edge_of_choice(is_chosen, cx)
                .on_mouse_down(
                    MouseButton::Right,
                    // The menu is about what is chosen.
                    cx.listener(move |this, _, window, cx| this.choose_by_key(&right, window, cx)),
                )
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.choose_by_key(&clicked, window, cx);
                    let item = this.chosen_item().cloned();
                    if let Some(item) = item.filter(|_| event.click_count() == 2) {
                        this.open(&item, window, cx);
                    }
                })),
        )
    }

    fn as_picture(
        &self,
        part: Stateful<Div>,
        item: &Item,
        stock: &Stock,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let (icon, colour) = look(item, stock, cx);
        let name = stock.name(item).cloned().unwrap_or_default();
        // The same name can stand in many folders.
        let says = self
            .folder_of(item, stock)
            .map_or_else(|| name.clone(), |folder| format!("{folder}/{name}").into());
        // The edge of the choice and the room beside the name.
        let room = scaled(PICTURE - 12., cx);
        let lines = in_two_lines(&name, &|part| width_of(part, window) <= room);
        let has_tip = self.wish.is_search() || lines.is_cut;
        part.size(scaled(PICTURE, cx))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .px_1()
            .pt_2()
            .gap_1()
            .when(has_tip, |it| {
                it.tooltip(move |window, cx| tip(says.clone()).build(window, cx))
            })
            .child(
                h_flex()
                    .size(scaled(56., cx))
                    .justify_center()
                    .child(Icon::new(icon).size(scaled(32., cx)).text_color(colour)),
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
            .children(Self::count_in(item, stock).map(|count| {
                div()
                    .text_small()
                    .text_color(cx.theme().muted_foreground)
                    .child(count)
            }))
    }

    /// Says how many files are in a folder.
    fn count_in(item: &Item, stock: &Stock) -> Option<SharedString> {
        match item {
            Item::Folder(path) => how_many(stock.folder(path)?, stock.missing),
            Item::Up | Item::File(_) => None,
        }
    }

    fn as_row(&self, part: Stateful<Div>, item: &Item, stock: &Stock, cx: &App) -> Stateful<Div> {
        let (icon, colour) = look(item, stock, cx);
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
            .child(Icon::new(icon).small().flex_shrink_0().text_color(colour))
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
                    file.map(|file| word_of(file).into()),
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

    /// Returns where something is that a search found.
    fn folder_of(&self, item: &Item, stock: &Stock) -> Option<SharedString> {
        let path = self.wish.is_search().then(|| stock.path(item))??;
        let folder = super::stock::around(path)?;
        Some(if folder == TOP {
            ASSETS.into()
        } else {
            for_the_screen(folder)
        })
    }

    fn choose_by_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.place_of(key) {
            self.choose(place, cx);
            self.on_files.focus(window, cx);
        }
    }

    fn choose(&mut self, place: usize, cx: &mut Context<Self>) {
        let item = self.shown.get(place).zip(self.stock.as_ref());
        self.chosen = item.map(|(item, stock)| (stock.key(item), place));
        self.scroll_to(place, cx);
        self.look_where_it_is_used(cx);
        cx.notify();
    }

    pub(super) fn scroll_to(&self, place: usize, cx: &App) {
        let row = place.checked_div(self.columns(cx)).unwrap_or(0);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    pub(super) fn scroll_to_the_start(&self) {
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    /// Leaves the search field for what it found.
    pub(super) fn go_to_the_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chosen.is_none() {
            self.choose(0, cx);
        }
        self.on_files.focus(window, cx);
    }

    fn hear_a_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, with) = (&event.keystroke, event.keystroke.modifiers);
        if with.control || with.platform || with.alt {
            return;
        }
        let now = self.chosen.as_ref().map(|(_, place)| *place);
        let way = way_of(
            &key.key,
            self.is_list(cx),
            LayoutDirection::global(cx).is_rtl(),
        );
        if let Some(way) = way {
            if let Some(place) = way.from(now, self.shown.len(), self.columns(cx)) {
                self.choose(place, cx);
            }
            return cx.stop_propagation();
        }
        match key.key.as_str() {
            "enter" => {
                if let Some(item) = self.chosen_item().cloned() {
                    self.open(&item, window, cx);
                }
                cx.stop_propagation();
            }
            "escape" if !self.wish.words.is_empty() => {
                self.end_the_search(window, cx);
                self.fill(cx);
                cx.stop_propagation();
            }
            _ => self.type_on(event, window, cx),
        }
    }

    /// A letter begins the search.
    fn type_on(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let letter = event.keystroke.key_char.as_deref();
        let Some(letter) = letter.filter(|it| !it.trim().is_empty()) else {
            return;
        };
        let letter = letter.to_owned();
        self.search.update(cx, |search: &mut InputState, cx| {
            search.focus(window, cx);
            search.replace(letter, window, cx);
        });
        cx.stop_propagation();
    }

    /// The menu of a folder or a file.
    pub(super) fn menu(
        &self,
        item: &Item,
        menu: PopupMenu,
        this: WeakEntity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let Some((stock, game)) = self.stock.as_ref().zip(self.game.as_ref()) else {
            return menu;
        };
        let Some(path) = stock.path(item).cloned() else {
            return menu;
        };
        let menu = menu.action_context(self.on_files.clone());
        let menu = match self.tab_of(item) {
            Some(open) => menu
                .menu(Text::new("assets.open"), Box::new(open))
                .separator(),
            None => menu,
        };
        let menu = match item {
            Item::Folder(folder) if manage::can_make(&self.project, cx) => {
                let (project, folder) = (self.project.clone(), folder.clone());
                let new = PopupMenuItem::new(Text::new("assets.new_scene"));
                menu.item(new.on_click(move |_, window, cx| {
                    manage::new_in(&project, Some(folder.to_string()), window, cx);
                }))
                .separator()
            }
            _ => menu,
        };
        let menu = match item {
            Item::Folder(folder) => {
                let (this, folder) = (this, folder.clone());
                let search = PopupMenuItem::new(Text::new("assets.search_here"));
                menu.item(search.on_click(move |_, window, cx| {
                    // Fails when the panel is gone.
                    drop(this.update(cx, |this, cx| {
                        this.go(&folder, window, cx);
                        this.ask_for_a_search(window, cx);
                    }));
                }))
            }
            Item::Up | Item::File(_) => menu,
        };
        let file = game.join(ASSETS).join(path.as_ref());
        let show = PopupMenuItem::new(Text::new("message.show_file"))
            .on_click(move |_, _, cx| messages::show_file(file.clone(), cx));
        menu.item(show)
    }

    /// The line at the bottom: how much is here, and where the chosen file is used.
    pub(super) fn line(&self, cx: &App) -> impl IntoElement + use<> {
        let is_folder = |item: &&Item| matches!(item, Item::Folder(_));
        let folders = self.shown.iter().filter(is_folder).count();
        let files = self.shown.len().saturating_sub(folders);
        let [folders, files] = [folders, files].map(|it| u64::try_from(it).unwrap_or(u64::MAX));
        let words = Text::new("assets.count.files").count(files, &[]);
        let words = if folders == 0 {
            words
        } else {
            let folders = Text::new("assets.count.folders").count(folders, &[]);
            Text::new("assets.count.both").with(&[("folders", &folders), ("files", &words)])
        };
        let words = if self.chosen.is_some() {
            Text::new("assets.count.chosen").with(&[("all", &words)])
        } else {
            words
        };
        let used = self.says_where_it_is_used();
        h_flex()
            .id("assets-line")
            .test_support()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .w_full()
            .h(scaled(ROW, cx))
            .px_3()
            .gap_4()
            .justify_between()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_color(cx.theme().muted_foreground)
            .child(text("how-many", words).w_auto())
            .children(used.map(|used| text("used", used).w_auto().flex_shrink_1().truncate()))
    }
}

/// Where a key goes among the files.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Way {
    Back,
    On,
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

fn way_of(key: &str, is_list: bool, turns: bool) -> Option<Way> {
    Some(match key {
        "up" => Way::Up,
        "down" => Way::Down,
        "left" | "right" if is_list => return None,
        "left" if turns => Way::On,
        "left" => Way::Back,
        "right" if turns => Way::Back,
        "right" => Way::On,
        "home" => Way::First,
        "end" => Way::Last,
        "pageup" => Way::PageUp,
        "pagedown" => Way::PageDown,
        _ => return None,
    })
}

impl Way {
    /// Returns the next place, or nothing when there are no files. The first key chooses the first one.
    fn from(self, now: Option<usize>, count: usize, columns: usize) -> Option<usize> {
        let last = count.checked_sub(1)?;
        let Some(now) = now else {
            return Some(if self == Self::Last { last } else { 0 });
        };
        let page = columns.saturating_mul(PAGE);
        // Below the last whole row there can be a shorter one.
        let row = |place: usize| place.checked_div(columns);
        let below = if row(now) == row(last) { now } else { last };
        Some(match self {
            Self::Back => now.saturating_sub(1),
            Self::On => now.saturating_add(1).min(last),
            Self::Up => now.checked_sub(columns).unwrap_or(now),
            Self::Down => Some(now.saturating_add(columns))
                .filter(|next| *next <= last)
                .unwrap_or(below),
            Self::PageUp => now.saturating_sub(page),
            Self::PageDown => now.saturating_add(page).min(last),
            Self::First => 0,
            Self::Last => last,
        })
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

fn look(item: &Item, stock: &Stock, cx: &App) -> (IconName, Hsla) {
    let theme = cx.theme();
    let place = match item {
        Item::Up => return (IconName::ArrowUp, theme.muted_foreground),
        Item::Folder(_) => return (IconName::Folder, theme.yellow),
        Item::File(place) => place,
    };
    let file = stock.file(*place);
    if file.is_some_and(is_of_blender) {
        return (IconName::Box, theme.warning);
    }
    let kind = file.map_or(AssetKind::Other, |it| it.kind);
    let colour = match kind {
        AssetKind::Scene | AssetKind::Read(FileKind::Model) => theme.blue,
        AssetKind::Read(FileKind::Picture) => theme.cyan,
        AssetKind::Read(FileKind::Sound) => theme.green,
        _ => theme.muted_foreground,
    };
    (icon_of(kind), colour)
}

/// Lets the arrow down leave the search field.
pub(super) fn from_the_field(part: Div, cx: &Context<AssetsPanel>) -> Div {
    part.on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
        let is_in_field = this.search.focus_handle(cx).is_focused(window);
        if event.keystroke.key == "down" && is_in_field {
            this.go_to_the_files(window, cx);
            cx.stop_propagation();
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::{Way, way_of};

    #[test]
    fn the_keys_go_through_rows_of_pictures() {
        // Three rows of four, and two in the last one.
        let from = |way: Way, now| way.from(Some(now), 14, 4).unwrap();
        assert_eq!([from(Way::Down, 1), from(Way::Up, 5)], [5, 1]);
        assert_eq!([from(Way::Down, 11), from(Way::Down, 12)], [13, 12]);
        assert_eq!([from(Way::Up, 2), from(Way::Back, 0)], [2, 0]);
        assert_eq!([from(Way::On, 13), from(Way::PageDown, 3)], [13, 13]);
        assert_eq!(Way::Down.from(None, 14, 4), Some(0));
        assert_eq!(Way::Last.from(None, 14, 4), Some(13));
        assert_eq!(Way::Down.from(None, 0, 4), None);
        assert_eq!(way_of("left", false, true), Some(Way::On));
        assert_eq!(way_of("left", true, false), None);
    }
}
