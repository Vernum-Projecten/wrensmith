// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys that a person chose for a command, in place of those of the app.

use std::collections::BTreeMap;

use gpui_kit::{App, BorrowAppContext, KeyBinding, KeyBindingMetaIndex, Keystroke, SharedString};
use wrensmith_project::settings::Shortcut as Chosen;

use super::{Item, Menus, Name, SYSTEM, Shortcut, WINDOW_CONTEXT, show};

/// Marks the bindings of the menus among all others, such as those of GPUI Kit.
const OURS: KeyBindingMetaIndex = KeyBindingMetaIndex(1);

/// The keys that do something else than typing a letter, by the names of GPUI.
const NAMED: [&str; 15] = [
    "backspace",
    "delete",
    "down",
    "end",
    "enter",
    "escape",
    "home",
    "insert",
    "left",
    "pagedown",
    "pageup",
    "right",
    "space",
    "tab",
    "up",
];

/// A command that can have a shortcut.
#[derive(Clone, Debug)]
pub(crate) struct Command {
    /// The permanent name, such as `wrensmith::Quit`.
    pub(crate) id: &'static str,
    pub(crate) name: SharedString,
    pub(crate) menu: SharedString,
    /// What runs it now. Each of them is one or more presses after each other.
    pub(crate) keys: Vec<Vec<Keystroke>>,
}

impl Command {
    /// Whether these keys run it, or are the beginning of what runs it.
    pub(crate) fn has(&self, keys: &[Keystroke]) -> bool {
        self.keys.iter().any(|own| collide(own, keys))
    }

    /// Returns the keys that it keeps when these run another command.
    pub(crate) fn without(&self, keys: &[Keystroke]) -> Vec<Vec<Keystroke>> {
        let own = self.keys.iter();
        own.filter(|own| !collide(own, keys)).cloned().collect()
    }
}

/// Reads keys such as `cmd-shift-z`, or several presses with spaces between them.
///
/// GPUI also reads names that no key has. Keys that only type something do not count, because
/// then nobody could type it any more.
pub(crate) fn read(keys: &str) -> Option<Vec<Keystroke>> {
    let strokes = keys.split_whitespace().map(|stroke| {
        // NOTE: the reason is always the same: these are no keys.
        let stroke = Keystroke::parse_with_os(stroke, SYSTEM).ok()?;
        is_a_key(&stroke.key).then_some(stroke)
    });
    let strokes: Vec<_> = strokes.collect::<Option<_>>()?;
    strokes.first().is_some_and(is_free).then_some(strokes)
}

/// Whether a press can run a command, and does not type or move in a text.
pub(crate) fn is_free(stroke: &Keystroke) -> bool {
    let with = &stroke.modifiers;
    let is_alone = !(with.platform || with.control || with.alt);
    let key = stroke.key.as_str();
    let is_with_shift = with.shift && matches!(key, "escape" | "insert");
    !stroke.is_modifier_key() && (!is_alone || is_function_key(key) || is_with_shift)
}

fn is_a_key(key: &str) -> bool {
    let mut signs = key.chars();
    let is_one_sign = signs.next().is_some() && signs.next().is_none();
    is_one_sign || NAMED.contains(&key) || is_function_key(key)
}

fn is_function_key(key: &str) -> bool {
    let number = key.strip_prefix('f').and_then(|number| number.parse().ok());
    number.is_some_and(|number: u8| (1..=35).contains(&number))
}

/// Whether one of them is the beginning of the other, so that only one of them can work.
fn collide(one: &[Keystroke], other: &[Keystroke]) -> bool {
    let mut both = one.iter().zip(other);
    both.all(|(one, other)| one.modifiers == other.modifiers && one.key == other.key)
}

impl Menus {
    /// Returns the shortcuts that count: those of the app, and over them what the person chose.
    pub(super) fn counting(&self) -> Vec<Shortcut> {
        let ours = self.shortcuts.iter().filter(|shortcut| {
            let name = shortcut.action.name();
            !self.chosen.contains_key(name) || shortcut.context != self.context_of(name)
        });
        let own = self.chosen.iter().flat_map(|(name, keys)| {
            let action = self.commands_with(name).next().and_then(Item::action);
            let context = self.context_of(name);
            let one = move |keys: &String| {
                Some(Shortcut {
                    keys: keys.clone(),
                    action: action?.boxed_clone(),
                    context,
                })
            };
            keys.iter().filter_map(one)
        });
        let ours = ours.map(|shortcut| Shortcut {
            keys: shortcut.keys.clone(),
            action: shortcut.action.boxed_clone(),
            context: shortcut.context,
        });
        ours.chain(own).collect()
    }

    /// Returns where the keys of a command count: in the whole window, or in the part that the
    /// command is about.
    fn context_of(&self, name: &str) -> &'static str {
        let own = self.shortcuts.iter();
        let mut own = own.filter(|shortcut| shortcut.action.name() == name);
        let first = own.next().map_or(WINDOW_CONTEXT, Shortcut::context);
        if own.any(|shortcut| shortcut.context == WINDOW_CONTEXT) {
            return WINDOW_CONTEXT;
        }
        first
    }

    fn commands_with(&self, name: &str) -> impl Iterator<Item = &Item> {
        let items = self.items.iter();
        items.filter(move |item| item.action().is_some_and(|action| action.name() == name))
    }

    /// Returns every command that can have keys, in the order of the menus.
    ///
    /// A command for one thing out of several, such as a recent project, has no name of its own.
    pub(crate) fn commands(&self) -> Vec<Command> {
        let counting = self.counting();
        let of = |item: &Item| {
            let action = item.action()?;
            let id = action.name();
            let is_one = matches!(item.name, Name::Text(_)) && self.commands_with(id).count() == 1;
            let context = self.context_of(id);
            let keys = counting.iter();
            let keys = keys.filter(|it| it.action.partial_eq(action) && it.context == context);
            is_one.then(|| Command {
                id,
                name: item.name(),
                menu: item.menu(),
                keys: keys.filter_map(|shortcut| read(&shortcut.keys)).collect(),
            })
        };
        self.items.iter().filter_map(of).collect()
    }

    /// Returns every other command that these keys run too.
    ///
    /// Two commands of the app can have the same keys, where one is only for a part of the window.
    pub(crate) fn also_run_by(&self, id: &str, keys: &[Keystroke]) -> Vec<Command> {
        let is_ours = |id: &str| !self.chosen.contains_key(id);
        let is_same = |command: &Command| {
            let is_meant = is_ours(id) && is_ours(command.id);
            command.id != id
                && !(is_meant && self.context_of(id) != self.context_of(command.id))
                && command.has(keys)
        };
        self.commands().into_iter().filter(is_same).collect()
    }
}

/// Lets these keys count in every window at once, and shows them in the menus.
pub(crate) fn choose(all: &BTreeMap<String, Chosen>, cx: &mut App) {
    if !cx.has_global::<Menus>() {
        cx.set_global(Menus::new(SYSTEM));
    }
    let keys = |chosen: &Chosen| match chosen {
        Chosen::Ours => None,
        Chosen::None => Some(Vec::new()),
        // Keys that do not exist leave the command with those of the app.
        Chosen::Keys(keys) => {
            let is_good = !keys.is_empty() && keys.iter().all(|keys| read(keys).is_some());
            is_good.then(|| keys.clone())
        }
    };
    let chosen: BTreeMap<_, _> = all
        .iter()
        .filter_map(|(name, chosen)| Some((name.clone(), keys(chosen)?)))
        .collect();
    if cx.global::<Menus>().chosen != chosen {
        cx.update_global(|menus: &mut Menus, _| menus.chosen = chosen);
        bind(cx);
        show(cx);
    }
}

/// Binds the keys that count now, in place of those from before.
pub(super) fn bind(cx: &mut App) {
    let bound = cx.key_bindings();
    let others = bound.borrow().bindings().cloned().collect::<Vec<_>>();
    let others = others.into_iter().filter(|key| key.meta() != Some(OURS));
    cx.update_global(|menus: &mut Menus, cx| {
        let hidden = std::mem::take(&mut menus.hidden).into_iter();
        // GPUI Kit binds some commands too, such as Copy in a field. The choice counts there too.
        let (hidden, others): (Vec<_>, Vec<_>) = hidden
            .chain(others)
            .partition(|key| menus.chosen.contains_key(key.action().name()));
        menus.hidden = hidden;
        let counting = menus.counting().into_iter();
        // NOTE: no specification governs this: our own design. Misspelt keys leave an item
        // without a shortcut, and a test finds them.
        let ours = counting.filter_map(|shortcut| shortcut.binding(cx));
        let ours: Vec<KeyBinding> = ours.map(|key| key.with_meta(OURS)).collect();
        cx.clear_key_bindings();
        cx.bind_keys(others.into_iter().chain(ours));
    });
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn only_keys_that_exist_and_type_nothing_count() {
        for good in [
            "ctrl-z",
            "cmd-shift-p",
            "f6",
            "shift-f35",
            "shift-escape",
            "alt--",
            "ctrl-k ctrl-m",
            "ctrl-k m",
            "ctrl-pagedown",
            "ctrl-\u{e9}",
        ] {
            assert!(read(good).is_some(), "{good}");
        }
        for bad in [
            "",
            " ",
            "banana",
            "ctrl-banana",
            "a",
            "shift-a",
            "A",
            "enter",
            "tab",
            "up",
            "f36",
            "f0",
            "ctrl",
            "shift",
            "ctrl-a-b",
            "m ctrl-k",
        ] {
            assert!(read(bad).is_none(), "{bad}");
        }
    }
}
