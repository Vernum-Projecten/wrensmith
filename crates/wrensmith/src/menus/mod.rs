// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menus, and the shortcuts of their items.
//!
//! Each feature adds its own items with [`add`], and gives every item a fixed place. One
//! list feeds the bar of macOS, the bar inside the window on Windows and Linux, and the
//! command palette.

mod item;
pub(crate) mod keys;
mod place;

use std::collections::BTreeMap;

use gpui_kit::base::actions::Cancel;
use gpui_kit::component::GlobalState;
use gpui_kit::component::menu::set_window_menu;
use gpui_kit::{
    Action, App, BorrowAppContext, Global, KeyBinding, Menu, MenuItem, OperatingSystem, Window,
};

use crate::language::Text;
use item::Does;

pub(crate) use item::Edit;
pub use item::{Item, Name, Off, Shortcut, State};
pub use place::{MenuName, Place};

/// The system that this app is built for.
pub const SYSTEM: OperatingSystem = if cfg!(target_os = "macos") {
    OperatingSystem::Mac
} else if cfg!(target_os = "windows") {
    OperatingSystem::Windows
} else {
    OperatingSystem::Linux
};

/// The key context that every window of the app has.
pub const WINDOW_CONTEXT: &str = "Wrensmith";

/// The items of all menus on one system.
#[derive(Debug)]
pub struct Menus {
    system: OperatingSystem,
    items: Vec<Item>,
    /// The keys that the app comes with.
    shortcuts: Vec<Shortcut>,
    /// What the person chose, by the name of the command. An empty list stands for no keys.
    chosen: BTreeMap<String, Vec<String>>,
    /// The bindings of GPUI Kit that do not count because of such a choice.
    hidden: Vec<KeyBinding>,
}

impl Global for Menus {}

impl Menus {
    /// Returns menus without items.
    #[must_use]
    pub fn new(system: OperatingSystem) -> Self {
        Self {
            system,
            items: Vec::new(),
            shortcuts: Vec::new(),
            chosen: BTreeMap::new(),
            hidden: Vec::new(),
        }
    }

    /// Says whether the menus are for macOS, which has a menu for the app itself.
    #[must_use]
    pub fn is_mac(&self) -> bool {
        self.system == OperatingSystem::Mac
    }

    /// Adds an item that runs an action.
    pub fn item(&mut self, place: Place, name: impl Into<Name>, action: impl Action) {
        self.push(place, name.into(), Does::Action(Box::new(action)), true);
    }

    /// Adds an item whose keys the menu bar of a Mac may not take, because a text needs them. It runs `in_the_bar` there,
    /// which has no keys.
    pub(crate) fn item_without_keys(
        &mut self,
        place: Place,
        name: impl Into<Name>,
        action: impl Action,
        in_the_bar: impl Action,
    ) {
        self.item(place, name, action);
        let item = self.items.iter_mut().find(|item| item.place == place);
        if let Some(item) = item.filter(|_| self.system == OperatingSystem::Mac) {
            item.in_the_bar = Some(Box::new(in_the_bar));
        }
    }

    /// Adds an item to a menu inside a menu. Those of one name stand together, and their
    /// groups have a line in between.
    pub(crate) fn item_in(
        &mut self,
        under: Text,
        place: Place,
        name: impl Into<Name>,
        action: impl Action,
    ) {
        self.boxed_item_in(under, place, name, Box::new(action));
    }

    /// Adds such an item for an action that is in a list with others.
    pub(crate) fn boxed_item_in(
        &mut self,
        under: Text,
        place: Place,
        name: impl Into<Name>,
        action: Box<dyn Action>,
    ) {
        self.push_in(Some(under), place, name.into(), Does::Action(action), true);
    }

    /// Adds a command that only the command palette shows, under the name of its menu.
    pub fn command(&mut self, place: Place, name: impl Into<Name>, action: impl Action) {
        self.push(place, name.into(), Does::Action(Box::new(action)), false);
    }

    /// Adds an item for an action that is in a list with others.
    pub(crate) fn boxed_item(&mut self, place: Place, name: Text, action: Box<dyn Action>) {
        self.push(place, name.into(), Does::Action(action), true);
    }

    /// Adds such a command for an action that is in a list with others.
    pub(crate) fn boxed_command(&mut self, place: Place, name: Text, action: Box<dyn Action>) {
        self.push(place, name.into(), Does::Action(action), false);
    }

    /// Adds such a command with a shortcut that works in every window.
    pub fn command_with_keys(
        &mut self,
        place: Place,
        name: impl Into<Name>,
        action: impl Action,
        keys: &str,
    ) {
        self.shortcut(keys, action.boxed_clone(), WINDOW_CONTEXT);
        self.command(place, name, action);
    }

    /// Takes one group out of a menu, so that its feature can fill it again.
    pub(crate) fn clear(&mut self, menu: MenuName, group: u16) {
        self.items.retain(|item| {
            let Place(in_menu, in_group, _) = item.place;
            (in_menu, in_group) != (menu, group)
        });
    }

    /// Takes out what a menu inside a menu holds, and leaves the rest of its group.
    pub(crate) fn clear_submenu(&mut self, menu: MenuName, group: u16) {
        self.items.retain(|item| {
            let Place(in_menu, in_group, _) = item.place;
            item.under.is_none() || (in_menu, in_group) != (menu, group)
        });
    }

    /// Adds an item with a shortcut that works in every window.
    ///
    /// `mod-` stands for Command on macOS and for Control on Windows and Linux.
    pub fn item_with_keys(
        &mut self,
        place: Place,
        name: impl Into<Name>,
        action: impl Action,
        keys: &str,
    ) {
        self.shortcut(keys, action.boxed_clone(), WINDOW_CONTEXT);
        self.item(place, name, action);
    }

    pub(crate) fn edit(
        &mut self,
        place: Place,
        name: Text,
        action: impl Action,
        edit: Edit,
        keys: &str,
    ) {
        self.shortcut(keys, action.boxed_clone(), WINDOW_CONTEXT);
        self.push(place, name.into(), Does::Edit(Box::new(action), edit), true);
    }

    pub(crate) fn services(&mut self, place: Place) {
        let name = Text::new("menu.app.services").into();
        self.push(place, name, Does::Services, true);
    }

    /// Adds keys to an action in one key context.
    ///
    /// A menu shows the first keys of an action, so the keys of its item come first.
    pub(crate) fn shortcut(&mut self, keys: &str, action: Box<dyn Action>, context: &'static str) {
        let modifier = if self.is_mac() { "cmd-" } else { "ctrl-" };
        self.shortcuts.push(Shortcut {
            keys: keys.replace("mod-", modifier),
            action,
            context,
        });
    }

    fn push(&mut self, place: Place, name: Name, does: Does, is_in_menu: bool) {
        self.push_in(None, place, name, does, is_in_menu);
    }

    fn push_in(
        &mut self,
        under: Option<Text>,
        place: Place,
        name: Name,
        does: Does,
        is_in_menu: bool,
    ) {
        self.items.push(Item {
            place,
            under,
            name,
            does,
            state: State::default(),
            is_in_menu,
            in_the_bar: None,
        });
        self.items.sort_by_key(|item| item.place);
    }

    /// Checks or disables the item of an action. [`add`] shows it in the menus.
    pub(crate) fn mark(&mut self, action: &dyn Action, state: State) {
        for item in &mut self.items {
            if item.action().is_some_and(|own| own.partial_eq(action)) {
                item.state = state;
            }
        }
    }

    /// Gives the command of an action another name, for what has the focus. No menu shows it, so none is built again.
    pub(crate) fn name(&mut self, action: &dyn Action, name: &Name) {
        for item in &mut self.items {
            if !item.is_in_menu && item.action().is_some_and(|own| own.partial_eq(action)) {
                item.name = name.clone();
            }
        }
    }

    /// Returns the state of the item of an action, or nothing when it has no item.
    pub(crate) fn state(&self, action: &dyn Action) -> Option<State> {
        let mut items = self.items.iter();
        let item = items.find(|item| item.action().is_some_and(|own| own.partial_eq(action)));
        item.map(|item| item.state)
    }

    /// Returns every item in the order of the menus, also those that no menu shows.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Returns the shortcuts that the app comes with, in the order they were added.
    #[must_use]
    pub fn shortcuts(&self) -> &[Shortcut] {
        &self.shortcuts
    }

    /// Returns the menus for GPUI. A menu without items is left out.
    #[must_use]
    pub fn native(&self) -> Vec<Menu> {
        let mut menus = Vec::new();
        for name in MenuName::ALL {
            let mut items = Vec::new();
            let mut last_group = None;
            let mut inside: Option<(Text, Vec<MenuItem>)> = None;
            let submenu = |(name, items): (Text, Vec<MenuItem>)| {
                MenuItem::submenu(Menu::new(name).items(items))
            };
            let shown = |item: &&Item| item.is_in_menu && item.state.off != Some(Off::LeftOut);
            for item in self.items.iter().filter(shown) {
                let Place(menu, group, _) = item.place;
                if menu != name {
                    continue;
                }
                if inside.as_ref().map(|(name, _)| *name) != item.under {
                    items.extend(inside.take().map(submenu));
                }
                if last_group.is_some_and(|last| last != group) {
                    let inside = inside.as_mut().map(|(_, inside)| inside);
                    inside.unwrap_or(&mut items).push(MenuItem::separator());
                }
                last_group = Some(group);
                match item.under {
                    Some(name) => {
                        let (_, inside) = inside.get_or_insert_with(|| (name, Vec::new()));
                        inside.push(item.native());
                    }
                    None => items.push(item.native()),
                }
            }
            items.extend(inside.take().map(submenu));
            if !items.is_empty() {
                menus.push(Menu::new(name.text()).items(items));
            }
        }
        menus
    }
}

/// Lets a feature add or mark its items, and shows the menus with them.
///
/// The feature connects its actions itself.
pub fn add(cx: &mut App, feature: impl FnOnce(&mut Menus)) {
    if !cx.has_global::<Menus>() {
        cx.set_global(Menus::new(SYSTEM));
    }
    let count = |cx: &App| {
        let menus = cx.global::<Menus>();
        (menus.items.len(), menus.shortcuts.len())
    };
    let old = count(cx);
    cx.update_global(|menus: &mut Menus, _| feature(menus));

    // A choice of the person can be about a command that comes only now.
    if count(cx) != old {
        keys::bind(cx);
    }
    show(cx);
}

/// Marks items, and builds the menus again only when something is different.
pub(crate) fn mark(mut marks: Vec<(Box<dyn Action>, State)>, cx: &mut App) {
    let menus = cx.global::<Menus>();
    marks.retain(|(action, state)| {
        let now = menus.state(action.as_ref());
        now.is_some_and(|now| now != *state)
    });
    if marks.is_empty() {
        return;
    }
    // Every menu is built again, so this waits until the window has its new form.
    cx.defer(move |cx| {
        add(cx, |menus| {
            for (action, state) in marks {
                menus.mark(action.as_ref(), state);
            }
        });
    });
}

/// Shows the menus as they are now.
fn show(cx: &mut App) {
    let menus = cx.global::<Menus>();
    let native = menus.native();
    let inside = menus.native().into_iter().map(Menu::owned).collect();

    // The menus of macOS copy the shortcuts at the moment they are set.
    cx.set_menus(native);
    set_window_menu(&MenuName::Window.text(), cx);
    GlobalState::global_mut(cx).set_app_menus(inside);
}

/// Closes a menu that is open in the window, and then calls `then`.
///
/// The shortcuts of the app work in an open menu too. What they open would lie below it.
pub(crate) fn close_open(
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    // NOTE: gpui-component 1.2.0, `popup_menu.rs`: the key context of every menu of GPUI Kit.
    const MENU: &str = "PopupMenu";
    if window.context_stack().iter().any(|it| it.contains(MENU)) {
        window.dispatch_action(Box::new(Cancel), cx);
    }
    after_menu(window, cx, then);
}

/// Calls `then` when a menu that closes now gave the focus back.
pub(crate) fn after_menu(
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    // The menu asks its popover to close in between, and that gives the focus back.
    window.defer(cx, |window, cx| window.defer(cx, then));
}
