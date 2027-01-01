// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One item of a menu, and the keys that do the same.

use std::rc::Rc;

use gpui_kit::{
    Action, App, KeyBinding, KeyBindingContextPredicate, MenuItem, OsAction, SharedString,
    SystemMenuType,
};

use super::Place;
use crate::language::Text;

/// One command of the app: an item of a menu, or one that only the command palette shows.
#[derive(Debug)]
pub struct Item {
    pub(super) place: Place,
    /// The menu inside the menu that holds it.
    pub(super) under: Option<Text>,
    pub(super) name: Name,
    pub(super) does: Does,
    pub(super) state: State,
    /// What the menu bar of a Mac runs instead, when it may not show the keys.
    pub(super) in_the_bar: Option<Box<dyn Action>>,
    pub(super) is_in_menu: bool,
}

/// What an item is called.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Name {
    /// Words of the app, in the current language.
    Text(Text),
    /// Words of the app around a name that a person typed. The text has `%{name}` for it.
    Named(Text, SharedString),
    /// A name that is no text of the app, such as that of a project, as the screen may show it.
    Foreign(SharedString),
}

impl Name {
    /// Returns the words in the current language.
    #[must_use]
    pub fn words(&self) -> SharedString {
        match self {
            Self::Text(text) => (*text).into(),
            Self::Named(text, name) => text.with(&[("name", name)]),
            Self::Foreign(name) => name.clone(),
        }
    }
}

impl From<Text> for Name {
    fn from(text: Text) -> Self {
        Self::Text(text)
    }
}

/// What a menu shows about an item, besides its name.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct State {
    /// The item has a check mark, because it is what the person chose.
    pub checked: bool,
    /// The item does nothing now.
    pub off: Option<Off>,
}

/// Why an item does nothing now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Off {
    /// Everybody can guess it, so the item is grey as in every other app.
    Grey,
    /// Nobody can guess it, and an item has no room for a reason. The list with every command
    /// says it.
    LeftOut,
}

#[derive(Debug)]
pub(super) enum Does {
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
        self.name.words()
    }

    /// Returns the name of the menu that holds it, or of the menu inside that one.
    #[must_use]
    pub fn menu(&self) -> SharedString {
        let Place(menu, ..) = self.place;
        self.under.map_or_else(|| menu.text(), Into::into)
    }

    /// Returns whether a menu shows it. The command palette shows every item.
    #[must_use]
    pub fn is_in_menu(&self) -> bool {
        self.is_in_menu
    }

    /// Returns the action of the item. Only the menu of the services has none.
    #[must_use]
    pub fn action(&self) -> Option<&dyn Action> {
        match &self.does {
            Does::Action(action) | Does::Edit(action, _) => Some(action.as_ref()),
            Does::Services => None,
        }
    }

    /// Returns whether the item is checked, and why it does nothing now.
    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// Whether it changes or copies a text, as the menu of every system can.
    pub(crate) const fn is_edit(&self) -> bool {
        matches!(self.does, Does::Edit(..))
    }

    pub(super) fn native(&self) -> MenuItem {
        let (action, os_action) = match &self.does {
            Does::Action(action) => (self.in_the_bar.as_ref().unwrap_or(action), None),
            Does::Edit(action, edit) => (action, Some(edit.os_action())),
            Does::Services => {
                return MenuItem::os_submenu(self.name(), SystemMenuType::Services);
            }
        };
        MenuItem::Action {
            name: self.name(),
            action: action.boxed_clone(),
            os_action,
            checked: self.state.checked,
            disabled: self.state.off.is_some(),
        }
    }
}

/// Keys that run an action in a key context.
#[derive(Debug)]
pub struct Shortcut {
    pub(super) keys: String,
    pub(super) action: Box<dyn Action>,
    pub(super) context: &'static str,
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

    /// Returns the key context in which the keys count.
    #[must_use]
    pub fn context(&self) -> &'static str {
        self.context
    }

    /// Returns the binding for GPUI, or `None` when the keys or the context are misspelt.
    #[must_use]
    pub fn binding(&self, cx: &App) -> Option<KeyBinding> {
        let context = KeyBindingContextPredicate::parse(self.context).ok()?;
        let action = self.action.boxed_clone();
        KeyBinding::load(&self.keys, action, Some(Rc::new(context)), false, None, cx).ok()
    }
}
