// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use toml_edit::Item;

use crate::Foreign;

/// The screen shows this many signs of a value.
const MOST: usize = 80;

/// One value as it stands in a settings file, for the screen of the user who wrote it.
///
/// Somebody can have pasted a password there. So neither [`Debug`](fmt::Debug) nor an error has the text,
/// and it cannot get into a log by accident. Only [`ValueText::to_show`] gives it.
#[derive(Clone, Eq, PartialEq)]
pub struct ValueText(String);

impl ValueText {
    pub(super) fn of(name: &str, item: &Item) -> Self {
        let text = match item {
            Item::None => name.to_owned(),
            Item::Value(value) => {
                let mut value = value.clone();
                value.decor_mut().clear();
                format!("{name} = {value}")
            }
            Item::Table(_) => format!("[{name}]"),
            Item::ArrayOfTables(_) => format!("[[{name}]]"),
        };
        let mut signs = text.chars();
        let mut short: String = signs.by_ref().take(MOST).collect();
        if signs.next().is_some() {
            short.push('\u{2026}');
        }
        Self(short)
    }

    /// Returns it on one short line, such as `text_size = "huge"`. Signs that nobody sees are written
    /// out. Never log this.
    #[must_use]
    pub fn to_show(&self) -> String {
        Foreign::<String>::from(self.0.as_str()).to_string()
    }
}

impl fmt::Debug for ValueText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ValueText(..)")
    }
}
