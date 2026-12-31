// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;

use toml_edit::{Array, Item, TableLike, Value};

use super::setting::Check;
use super::{Kind, Level, ProblemKind, Reach, ValueMark, ValueProblem, ValueText};
use crate::Foreign;

/// The table with the shortcuts.
pub(super) const TABLE: &str = "shortcuts";

/// Which keys run a command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Shortcut {
    /// Those that the app comes with.
    Ours,
    /// None at all.
    None,
    /// These, each in the notation of GPUI, such as `cmd-shift-z`. The app shows the first one.
    ///
    /// Nobody checked whether such keys exist.
    Keys(Vec<String>),
}

/// The shortcuts that the user chose, by the permanent name of a command, such as `wrensmith::Quit`.
#[derive(Clone, Debug, Default)]
pub struct Shortcuts {
    chosen: BTreeMap<String, Shortcut>,
    /// The line of each choice, for the screen.
    lines: BTreeMap<String, ValueText>,
    wrong: Vec<WrongShortcut>,
}

/// A shortcut in the file that does not count, so the command has the keys of the app.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct WrongShortcut {
    /// The name in the file. No command has to have it.
    pub command: Foreign<String>,
    /// Why it does not count.
    pub reason: ValueProblem,
    /// What stands there, for the screen.
    pub text: ValueText,
}

impl Shortcuts {
    /// Returns what the user chose for a command.
    #[must_use]
    pub fn get(&self, command: &str) -> &Shortcut {
        self.chosen.get(command).unwrap_or(&Shortcut::Ours)
    }

    /// Returns every choice in the file, also for a command that this app does not have.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Shortcut)> {
        let all = self.chosen.iter();
        all.map(|(command, shortcut)| (command.as_str(), shortcut))
    }

    /// Returns how a choice stands in the file, for one that names no command of this app.
    #[must_use]
    pub fn line(&self, command: &str) -> Option<&ValueText> {
        self.lines.get(command)
    }

    /// Returns what does not count.
    #[must_use]
    pub fn wrong(&self) -> &[WrongShortcut] {
        &self.wrong
    }

    pub(super) fn of(settings: &dyn TableLike) -> Self {
        let mut found = Self::default();
        let table = settings.get(TABLE).and_then(Item::as_table_like);
        for (command, item) in table.into_iter().flat_map(TableLike::iter) {
            match read(item) {
                Ok(shortcut) => {
                    let line = ValueText::of(command, item);
                    found.lines.insert(command.to_owned(), line);
                    found.chosen.insert(command.to_owned(), shortcut);
                }
                Err(reason) => found.wrong.push(WrongShortcut {
                    command: command.into(),
                    reason,
                    text: ValueText::of(command, item),
                }),
            }
        }
        found
    }
}

/// Reads one text, or a list of them. An empty list stands for no keys.
fn read(item: &Item) -> Result<Shortcut, ValueProblem> {
    let keys: Option<Vec<&str>> = match item.as_value() {
        Some(Value::String(one)) => Some(vec![one.value()]),
        Some(Value::Array(several)) => several.iter().map(Value::as_str).collect(),
        _ => None,
    };
    let is_text = |keys: &&str| !keys.trim().is_empty() && !keys.contains(char::is_control);
    match keys.ok_or(ValueProblem::NotKeys)? {
        keys if keys.is_empty() => Ok(Shortcut::None),
        keys if keys.iter().all(is_text) => {
            let keys = keys.into_iter().map(ToOwned::to_owned);
            Ok(Shortcut::Keys(keys.collect()))
        }
        _ => Err(ValueProblem::NotKeys),
    }
}

/// Returns nothing for the keys of the app, because they do not stand in the file.
pub(super) fn write(shortcut: &Shortcut) -> Option<Value> {
    match shortcut {
        Shortcut::Ours => None,
        Shortcut::None => Some(Array::new().into()),
        Shortcut::Keys(keys) => Some(match keys.as_slice() {
            [one] => one.as_str().into(),
            several => several.iter().map(String::as_str).collect::<Array>().into(),
        }),
    }
}

/// Finds what is wrong in the table. A project may not have one, because keys belong to the person.
pub(super) struct CheckShortcuts;

impl Check for CheckShortcuts {
    fn check(&self, level: Level, table: &dyn TableLike) -> Vec<ProblemKind> {
        let Some(item) = table.get(TABLE) else {
            return Vec::new();
        };
        if !Reach::UserOnly.allows(level) {
            return vec![ProblemKind::NotAllowed { setting: TABLE }];
        }
        let wrong = |reason, item| ProblemKind::Value {
            setting: TABLE,
            reason,
            mark: ValueMark::of(item),
        };
        let Some(all) = item.as_table_like() else {
            return vec![wrong(ValueProblem::WrongKind(Kind::Table), item)];
        };
        let wrong = all
            .iter()
            .filter_map(|(_, item)| Some(wrong(read(item).err()?, item)));
        wrong.collect()
    }
}
