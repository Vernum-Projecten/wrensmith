// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys that a person chose for a command, in place of those of the app.

use std::collections::BTreeMap;

use gpui_kit::{
    App, BorrowAppContext, KeyBinding, KeyBindingMetaIndex, KeyContext, Keystroke, OperatingSystem,
    SharedString,
};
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
    /// The key context in which its keys count.
    pub(crate) context: &'static str,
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

/// Whether a text field uses these keys itself, such as Ctrl-A, so that they run nothing else there.
pub(crate) fn belong_to_fields(keys: &[Keystroke], cx: &App) -> bool {
    let field = KeyContext::parse("Input").into_iter().collect::<Vec<_>>();
    let menus = cx.global::<Menus>();
    let bound = cx.key_bindings();
    let bound = bound.borrow();
    bound.bindings().any(|key| {
        let own: Vec<_> = key
            .keystrokes()
            .iter()
            .map(|one| one.inner().clone())
            .collect();
        // Those of a command, such as Copy, are told as that command.
        key.meta() != Some(OURS)
            && !menus.can_have_keys(key.action().name())
            && key.predicate().is_some_and(|there| there.eval(&field))
            && collide(&own, keys)
    })
}

/// Whether a press can run a command, and does not type or move in a text.
pub(crate) fn is_free(stroke: &Keystroke) -> bool {
    let with = &stroke.modifiers;
    let is_alone = !(with.platform || with.control || with.alt);
    let key = stroke.key.as_str();
    let is_with_shift = with.shift && matches!(key, "escape" | "insert");
    !stroke.is_modifier_key()
        && !types_with_alt(stroke, SYSTEM)
        && (!is_alone || is_function_key(key) || is_with_shift)
}

/// Whether Alt makes a sign out of this press, which a person then could not type any more.
///
/// On a Mac it does so with nearly every key of a text, such as `@` with L on a German keyboard, and GPUI
/// looks at the shortcuts first. Windows tells `AltGr` as Control with Alt, and only a real press knows its
/// sign. On Linux `AltGr` is no Alt.
fn types_with_alt(stroke: &Keystroke, system: OperatingSystem) -> bool {
    let with = &stroke.modifiers;
    let key = stroke.key.as_str();
    match system {
        OperatingSystem::Mac => {
            let types = is_one_sign(key) || matches!(key, "space" | "tab" | "enter");
            with.alt && !with.control && !with.platform && types
        }
        OperatingSystem::Windows => with.alt && with.control && stroke.key_char.is_some(),
        _ => false,
    }
}

fn is_a_key(key: &str) -> bool {
    is_one_sign(key) || NAMED.contains(&key) || is_function_key(key)
}

fn is_one_sign(key: &str) -> bool {
    let mut signs = key.chars();
    signs.next().is_some() && signs.next().is_none()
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

fn is_same(one: &[Keystroke], other: &[Keystroke]) -> bool {
    one.len() == other.len() && collide(one, other)
}

impl Menus {
    /// Returns the shortcuts that count: those of the app, and over them what the person chose.
    pub(super) fn counting(&self) -> Vec<Shortcut> {
        let ours = self.shortcuts.iter().filter(|shortcut| {
            let name = shortcut.action.name();
            self.chosen_for(name).is_none() || shortcut.context != self.context_of(name)
        });
        let own = self.chosen.iter();
        let own = own.filter(|(name, _)| self.can_have_keys(name));
        let own = own.flat_map(|(name, keys)| {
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

    /// Whether a person can give keys to the command with this name.
    ///
    /// One for one thing out of several, such as a recent project, has no name of its own. Everything
    /// else that has keys, such as Backspace in a text field, keeps them.
    pub(crate) fn can_have_keys(&self, name: &str) -> bool {
        let mut items = self.commands_with(name);
        let first = items.next().map(|item| &item.name);
        matches!(first, Some(Name::Text(_))) && items.next().is_none()
    }

    /// Returns the keys that the person chose for a command.
    fn chosen_for(&self, name: &str) -> Option<&Vec<String>> {
        let keys = self.chosen.get(name)?;
        self.can_have_keys(name).then_some(keys)
    }

    /// Returns every command that can have keys, in the order of the menus.
    pub(crate) fn commands(&self) -> Vec<Command> {
        let counting = self.counting();
        let of = |item: &Item| {
            let action = item.action()?;
            let id = action.name();
            let context = self.context_of(id);
            let keys = counting.iter();
            let keys = keys.filter(|it| it.action.partial_eq(action) && it.context == context);
            self.can_have_keys(id).then(|| Command {
                id,
                name: item.name(),
                menu: item.menu(),
                context,
                keys: keys.filter_map(|shortcut| read(&shortcut.keys)).collect(),
            })
        };
        self.items.iter().filter_map(of).collect()
    }

    /// Returns every other command that these keys run too.
    ///
    /// Two commands of the app can have the same keys, where one is only for a part of the window.
    pub(crate) fn also_run_by(&self, id: &str, keys: &[Keystroke]) -> Vec<Command> {
        self.others_with(id, keys, self.chosen_for(id).is_some())
    }

    /// Returns every other command that these keys run, when a person gives them to this one.
    pub(crate) fn taken_from(&self, id: &str, keys: &[Keystroke]) -> Vec<Command> {
        self.others_with(id, keys, !self.has_by_itself(id, keys))
    }

    /// Whether the app itself gives these keys to a command, and the person chose no others.
    pub(crate) fn has_by_itself(&self, id: &str, keys: &[Keystroke]) -> bool {
        let mut commands = self.commands().into_iter();
        self.chosen_for(id).is_none()
            && commands.any(|own| own.id == id && own.keys.iter().any(|own| is_same(own, keys)))
    }

    fn others_with(&self, id: &str, keys: &[Keystroke], is_chosen: bool) -> Vec<Command> {
        let is_other = |command: &Command| {
            let is_meant = !is_chosen && self.chosen_for(command.id).is_none();
            command.id != id
                && !(is_meant && self.context_of(id) != self.context_of(command.id))
                && command.has(keys)
        };
        self.commands().into_iter().filter(is_other).collect()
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
            .partition(|key| menus.chosen_for(key.action().name()).is_some());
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
    use gpui_kit::{Keystroke, OperatingSystem};

    use super::{read, types_with_alt};

    #[test]
    fn only_keys_that_exist_and_type_nothing_count() {
        for good in [
            "ctrl-z",
            "cmd-shift-p",
            "f6",
            "shift-f35",
            "shift-escape",
            "alt-f4",
            "alt-left",
            "ctrl-alt-l",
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
        let is_mac = cfg!(target_os = "macos");
        for option in ["alt--", "alt-l", "alt-shift-l", "alt-space", "alt-enter"] {
            assert_eq!(read(option).is_none(), is_mac, "{option}");
        }
    }

    #[test]
    fn a_press_with_alt_that_types_a_sign_is_known_on_each_system() {
        use OperatingSystem::{Linux, Mac, Windows};
        for (keys, sign, types) in [
            // Option with L is @ on a German Mac. Linux and Windows tell the letter, and type nothing.
            ("alt-l", Some("@"), [true, false, false]),
            // A key that waits for the next one, such as Option with U, has no sign yet.
            ("alt-u", None, [true, false, false]),
            // AltGr with Q on a German Windows.
            ("ctrl-alt-q", Some("@"), [false, true, false]),
            ("ctrl-alt-q", None, [false, false, false]),
            ("cmd-alt-l", None, [false, false, false]),
            ("alt-left", None, [false, false, false]),
        ] {
            let mut stroke = Keystroke::parse_with_os(keys, Linux).unwrap();
            stroke.key_char = sign.map(Into::into);
            let found = [Mac, Windows, Linux].map(|system| types_with_alt(&stroke, system));
            assert_eq!(found, types, "{keys} {sign:?}");
        }
    }
}
