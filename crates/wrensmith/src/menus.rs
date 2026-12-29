// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menus, and the shortcuts of their items.
//!
//! Each feature adds its own items with [`add`], and gives every item a fixed place. One
//! list feeds the bar of macOS and the bar inside the window on Windows and Linux.

use std::rc::Rc;

use gpui_kit::component::GlobalState;
use gpui_kit::component::menu::set_window_menu;
use gpui_kit::{
    Action, App, BorrowAppContext, Global, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem,
    OperatingSystem, OsAction, SharedString, SystemMenuType,
};

use crate::APP_NAME;
use crate::language::Text;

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

/// A menu of the bar, in the order of the bar.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MenuName {
    /// The menu with the name of the app, which only macOS has.
    App,
    /// Projects, scenes and files.
    File,
    /// Changes to what is selected.
    Edit,
    /// New things in the scene.
    Add,
    /// What the window shows.
    View,
    /// Playing and building the game.
    Game,
    /// Work of an agent.
    Task,
    /// Commits, branches and the history of the project.
    Git,
    /// Other programs and helpers.
    Tools,
    /// The windows of the app.
    Window,
    /// Help and facts about the app.
    Help,
}

impl MenuName {
    const ALL: [Self; 11] = [
        Self::App,
        Self::File,
        Self::Edit,
        Self::Add,
        Self::View,
        Self::Game,
        Self::Task,
        Self::Git,
        Self::Tools,
        Self::Window,
        Self::Help,
    ];

    fn text(self) -> SharedString {
        match self {
            Self::App => APP_NAME.into(),
            Self::File => Text::new("menu.file.title").into(),
            Self::Edit => Text::new("menu.edit.title").into(),
            Self::Add => Text::new("menu.add.title").into(),
            Self::View => Text::new("menu.view.title").into(),
            Self::Game => Text::new("menu.game.title").into(),
            Self::Task => Text::new("menu.task.title").into(),
            Self::Git => Text::new("menu.git.title").into(),
            Self::Tools => Text::new("menu.tools.title").into(),
            Self::Window => Text::new("menu.window.title").into(),
            Self::Help => Text::new("menu.help.title").into(),
        }
    }
}

/// Where an item stands: its menu, its group and its place in that group.
///
/// A line separates two groups. The numbers leave room for items of later features.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Place(pub MenuName, pub u16, pub u16);

/// One item of a menu.
#[derive(Debug)]
pub struct Item {
    place: Place,
    name: Text,
    does: Does,
}

#[derive(Debug)]
enum Does {
    Action(Box<dyn Action>),
    /// An action that macOS knows itself.
    Edit(Box<dyn Action>, Edit),
    /// The menu that macOS fills with the services of other apps.
    Services,
}

/// The actions for editing that every system has.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Edit {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl Edit {
    fn os_action(self) -> OsAction {
        match self {
            Self::Undo => OsAction::Undo,
            Self::Redo => OsAction::Redo,
            Self::Cut => OsAction::Cut,
            Self::Copy => OsAction::Copy,
            Self::Paste => OsAction::Paste,
            Self::SelectAll => OsAction::SelectAll,
        }
    }
}

impl Item {
    /// Returns the place of the item.
    #[must_use]
    pub fn place(&self) -> Place {
        self.place
    }

    /// Returns the text of the item in the current language.
    #[must_use]
    pub fn name(&self) -> SharedString {
        self.name.into()
    }

    /// Returns the action of the item. Only the menu of the services has none.
    #[must_use]
    pub fn action(&self) -> Option<&dyn Action> {
        match &self.does {
            Does::Action(action) | Does::Edit(action, _) => Some(action.as_ref()),
            Does::Services => None,
        }
    }

    fn native(&self) -> MenuItem {
        let (action, os_action) = match &self.does {
            Does::Action(action) => (action, None),
            Does::Edit(action, edit) => (action, Some(edit.os_action())),
            Does::Services => {
                return MenuItem::os_submenu(self.name(), SystemMenuType::Services);
            }
        };
        MenuItem::Action {
            name: self.name(),
            action: action.boxed_clone(),
            os_action,
            checked: false,
            disabled: false,
        }
    }
}

/// Keys that run an action in a key context.
#[derive(Debug)]
pub struct Shortcut {
    keys: String,
    action: Box<dyn Action>,
    context: &'static str,
}

impl Shortcut {
    /// Returns the keys in the notation of GPUI, such as `cmd-shift-z`.
    #[must_use]
    pub fn keys(&self) -> &str {
        &self.keys
    }

    /// Returns the action that the keys run.
    #[must_use]
    pub fn action(&self) -> &dyn Action {
        self.action.as_ref()
    }

    /// Returns the binding for GPUI, or `None` when the keys or the context are misspelt.
    #[must_use]
    pub fn binding(&self, cx: &App) -> Option<KeyBinding> {
        let context = KeyBindingContextPredicate::parse(self.context).ok()?;
        let action = self.action.boxed_clone();
        KeyBinding::load(&self.keys, action, Some(Rc::new(context)), false, None, cx).ok()
    }
}

/// The items of all menus on one system.
#[derive(Debug)]
pub struct Menus {
    system: OperatingSystem,
    items: Vec<Item>,
    shortcuts: Vec<Shortcut>,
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
        }
    }

    /// Says whether the menus are for macOS, which has a menu for the app itself.
    #[must_use]
    pub fn is_mac(&self) -> bool {
        self.system == OperatingSystem::Mac
    }

    /// Adds an item that runs an action.
    pub fn item(&mut self, place: Place, name: Text, action: impl Action) {
        self.push(place, name, Does::Action(Box::new(action)));
    }

    /// Adds an item with a shortcut that works in every window.
    ///
    /// `mod-` stands for Command on macOS and for Control on Windows and Linux.
    pub fn item_with_keys(&mut self, place: Place, name: Text, action: impl Action, keys: &str) {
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
        self.push(place, name, Does::Edit(Box::new(action), edit));
    }

    pub(crate) fn services(&mut self, place: Place) {
        self.push(place, Text::new("menu.app.services"), Does::Services);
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

    fn push(&mut self, place: Place, name: Text, does: Does) {
        self.items.push(Item { place, name, does });
        self.items.sort_by_key(|item| item.place);
    }

    /// Returns the items in the order of the menus.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Returns the shortcuts in the order they were added.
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
            for item in &self.items {
                let Place(menu, group, _) = item.place;
                if menu != name {
                    continue;
                }
                if last_group.is_some_and(|last| last != group) {
                    items.push(MenuItem::separator());
                }
                last_group = Some(group);
                items.push(item.native());
            }
            if !items.is_empty() {
                menus.push(Menu::new(name.text()).items(items));
            }
        }
        menus
    }
}

/// Lets a feature add its items, and shows the menus with them.
///
/// The feature connects its actions itself.
pub fn add(cx: &mut App, feature: impl FnOnce(&mut Menus)) {
    if !cx.has_global::<Menus>() {
        cx.set_global(Menus::new(SYSTEM));
    }
    let old = cx.global::<Menus>().shortcuts.len();
    cx.update_global(|menus: &mut Menus, _| feature(menus));

    let menus = cx.global::<Menus>();
    // NOTE: no specification governs this: our own design. Misspelt keys leave an item
    // without a shortcut, and a test finds them.
    let bindings: Vec<_> = menus
        .shortcuts
        .iter()
        .skip(old)
        .filter_map(|shortcut| shortcut.binding(cx))
        .collect();
    let native = menus.native();
    let inside = menus.native().into_iter().map(Menu::owned).collect();

    // The menus of macOS copy the shortcuts at the moment they are set.
    cx.bind_keys(bindings);
    cx.set_menus(native);
    set_window_menu(&MenuName::Window.text(), cx);
    GlobalState::global_mut(cx).set_app_menus(inside);
}
