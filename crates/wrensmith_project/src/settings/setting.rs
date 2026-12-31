// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use toml_edit::{Item, TableLike, Value};

use super::{
    Kind, Level, Problem, ProblemKind, Reach, Shortcuts, ValueMark, ValueProblem, ValueText,
};

/// One setting: its permanent name, who may set it, and how it is written.
#[derive(Clone, Copy, Debug)]
pub struct Setting<T> {
    name: &'static str,
    reach: Reach,
    default: fn() -> T,
    read: fn(&Item) -> Result<T, ValueProblem>,
    write: fn(&T) -> Value,
}

impl<T> Setting<T> {
    pub(super) const fn new(
        name: &'static str,
        reach: Reach,
        default: fn() -> T,
        read: fn(&Item) -> Result<T, ValueProblem>,
        write: fn(&T) -> Value,
    ) -> Self {
        Self {
            name,
            reach,
            default,
            read,
            write,
        }
    }

    /// Returns the name, such as `interface.theme` for `theme` in the table `[interface]`.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Returns which levels may set it.
    #[must_use]
    pub const fn reach(&self) -> Reach {
        self.reach
    }

    pub(super) fn write(&self, value: &T) -> Value {
        (self.write)(value)
    }

    /// Reads the value at one level, or finds that the level does not have it.
    fn at(&self, level: Level, table: &dyn TableLike) -> Result<Option<T>, ProblemKind> {
        let setting = self.name;
        let wrong = |reason, item| ProblemKind::Value {
            setting,
            reason,
            mark: ValueMark::of(item),
        };
        let Some(item) = find(table, self.name)
            .map_err(|in_the_way| wrong(ValueProblem::WrongKind(Kind::Table), in_the_way))?
        else {
            return Ok(None);
        };
        if !self.reach.allows(level) {
            return Err(ProblemKind::NotAllowed { setting });
        }
        (self.read)(item)
            .map(Some)
            .map_err(|reason| wrong(reason, item))
    }
}

/// Follows a name such as `interface.theme` through the tables. Something else than a table on
/// the way is an error.
fn find<'a>(table: &'a dyn TableLike, name: &str) -> Result<Option<&'a Item>, &'a Item> {
    match name.split_once('.') {
        None => Ok(table.get(name)),
        Some((first, rest)) => match table.get(first) {
            None => Ok(None),
            Some(item) => {
                let inner = item.as_table_like();
                find(inner.ok_or(item)?, rest)
            }
        },
    }
}

/// A setting whose type does not matter, to look for problems.
pub(super) trait Check: Sync {
    fn check(&self, level: Level, table: &dyn TableLike) -> Vec<ProblemKind>;
}

impl<T> Check for Setting<T> {
    fn check(&self, level: Level, table: &dyn TableLike) -> Vec<ProblemKind> {
        self.at(level, table).err().into_iter().collect()
    }
}

/// What one file says, and where the settings stand in it.
#[derive(Clone, Debug)]
pub(super) struct Layer {
    pub(super) level: Level,
    pub(super) file: PathBuf,
    pub(super) settings: Item,
}

/// All settings as the files had them at one moment. Asking for a value reads no file.
#[derive(Debug, Default)]
pub struct Settings {
    /// From the lowest level to the highest.
    layers: Vec<Layer>,
    problems: Vec<Problem>,
}

impl Settings {
    /// Puts the levels together and looks for problems in the settings that `known` lists.
    pub(super) fn new(
        layers: Vec<Layer>,
        mut problems: Vec<Problem>,
        known: &[&dyn Check],
    ) -> Self {
        for layer in &layers {
            let Some(table) = layer.settings.as_table_like() else {
                continue;
            };
            let found = known.iter().flat_map(|one| one.check(layer.level, table));
            problems.extend(found.map(|kind| Problem {
                file: layer.file.clone(),
                level: layer.level,
                kind,
            }));
        }
        Self { layers, problems }
    }

    /// Returns the value that counts.
    #[must_use]
    pub fn get<T>(&self, setting: &Setting<T>) -> T {
        self.choose(setting).0
    }

    /// Returns the level that the value comes from.
    #[must_use]
    pub fn level<T>(&self, setting: &Setting<T>) -> Level {
        self.choose(setting).1
    }

    /// Returns everything that does not count, to show to the user.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Returns the shortcuts that the user chose. A project has none.
    #[must_use]
    pub fn shortcuts(&self) -> Shortcuts {
        let user = self.layers.iter().find(|layer| layer.level == Level::User);
        let table = user.and_then(|layer| layer.settings.as_table_like());
        table.map_or_default(Shortcuts::of)
    }

    /// Returns what stands in the file where a value is wrong, for the screen.
    ///
    /// For the shortcuts [`Shortcuts::wrong`] has the text of each one.
    #[must_use]
    pub fn text(&self, problem: &Problem) -> Option<ValueText> {
        let ProblemKind::Value { setting, .. } = problem.kind else {
            return None;
        };
        let mut layers = self.layers.iter();
        let layer =
            layers.find(|layer| layer.level == problem.level && layer.file == problem.file)?;
        let mut table = layer.settings.as_table_like()?;
        let mut names = setting.split('.').peekable();
        while let Some(name) = names.next() {
            let item = table.get(name)?;
            match item.as_table_like() {
                Some(inner) if names.peek().is_some() => table = inner,
                // One of the shortcuts in it is wrong, and not the table.
                Some(_) if setting == super::shortcuts::TABLE => return None,
                _ => return Some(ValueText::of(name, item)),
            }
        }
        None
    }

    fn choose<T>(&self, setting: &Setting<T>) -> (T, Level) {
        self.layers
            .iter()
            .rev()
            .find_map(|layer| {
                let table = layer.settings.as_table_like()?;
                // NOTE: our own design; `problems` reports a wrong value, and the next lower
                // level counts here.
                let value = setting.at(layer.level, table).ok()??;
                Some((value, layer.level))
            })
            .unwrap_or_else(|| ((setting.default)(), Level::Default))
    }
}
