// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

/// The highest function key.
const LAST_FUNCTION_KEY: u8 = 35;

/// A key, by what a keyboard with Latin letters has on it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(try_from = "RawKey", into = "RawKey")]
#[non_exhaustive]
pub enum Key {
    /// A key with a sign on it. A letter is small, also with Shift.
    Sign(char),
    /// F1 to F35.
    Function(u8),
    /// A key with a name.
    Named(NamedKey),
}

macro_rules! named_keys {
    ($($(#[$doc:meta])* $key:ident = $name:literal,)*) => {
        /// A key that has a name on it. Modifier keys come as
        /// [`Input::Modifiers`](super::Input::Modifiers).
        #[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
        #[non_exhaustive]
        pub enum NamedKey {
            $($(#[$doc])* #[serde(rename = $name)] $key,)*
        }

        impl NamedKey {
            fn of(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$key),)*
                    _ => None,
                }
            }
        }

        #[cfg(test)]
        pub(in crate::message) const NAMED_KEYS: &[&str] = &[$($name),*];
    };
}

named_keys! {
    /// The space bar.
    Space = "space",
    /// Enter, also on the number pad.
    Enter = "enter",
    /// Tab.
    Tab = "tab",
    /// Backspace, which is Delete on a Mac.
    Backspace = "backspace",
    /// Delete, which removes what is behind the cursor.
    Delete = "delete",
    /// Escape.
    Escape = "escape",
    /// Insert.
    Insert = "insert",
    /// Home.
    Home = "home",
    /// End.
    End = "end",
    /// Page up.
    PageUp = "pageup",
    /// Page down.
    PageDown = "pagedown",
    /// The arrow to the left.
    Left = "left",
    /// The arrow to the right.
    Right = "right",
    /// The arrow up.
    Up = "up",
    /// The arrow down.
    Down = "down",
    /// The key that opens a menu.
    Menu = "menu",
    /// The key of a browser for going back.
    Back = "back",
    /// The key of a browser for going forward.
    Forward = "forward",
}

impl Key {
    /// Finds the key by the name that GPUI gives it, such as `a`, `space` or `f5`.
    ///
    /// Returns nothing for a key that no game needs, such as the one that opens a mail program.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        let mut signs = name.chars();
        if let (Some(sign), None) = (signs.next(), signs.next()) {
            return Self::sign(sign);
        }
        if let Some(number) = name.strip_prefix('f').and_then(|rest| rest.parse().ok()) {
            return Self::function(number);
        }
        NamedKey::of(name).map(Self::Named)
    }

    /// Returns the key with this sign, in small letters.
    fn sign(sign: char) -> Option<Self> {
        if sign == ' ' {
            return Some(Self::Named(NamedKey::Space));
        }
        let mut small = sign.to_lowercase();
        match (small.next(), small.next()) {
            _ if sign.is_control() => None,
            (Some(small), None) => Some(Self::Sign(small)),
            _ => Some(Self::Sign(sign)),
        }
    }

    fn function(number: u8) -> Option<Self> {
        (1..=LAST_FUNCTION_KEY)
            .contains(&number)
            .then_some(Self::Function(number))
    }
}

/// The form for the other process, before it is checked.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum RawKey {
    Sign(char),
    Function(u8),
    Named(NamedKey),
}

impl TryFrom<RawKey> for Key {
    type Error = &'static str;

    fn try_from(raw: RawKey) -> Result<Self, Self::Error> {
        match raw {
            RawKey::Sign(sign) => Self::sign(sign),
            RawKey::Function(number) => Self::function(number),
            RawKey::Named(key) => Some(Self::Named(key)),
        }
        .ok_or("no such key")
    }
}

impl From<Key> for RawKey {
    fn from(key: Key) -> Self {
        match key {
            Key::Sign(sign) => Self::Sign(sign),
            Key::Function(number) => Self::Function(number),
            Key::Named(key) => Self::Named(key),
        }
    }
}
