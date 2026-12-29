// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use super::setting::{Layer, Setting, Settings};
use super::{ALL, Kind, Level, Problem, ProblemKind, ValueProblem};
use crate::document::{self, ChangeError, Changed, Format, Found};
use crate::folders::Folders;
use crate::path::{PathError, ProjectRoot};
use crate::save::Access;

const FORMAT: Format = Format::FIRST;

/// The table of the settings in `wrensmith.toml`, which holds more than settings.
const TABLE: &str = "settings";

/// A reason why a setting was not changed. The file is still as it was.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SetError {
    /// The level may not set this setting.
    #[error("`{setting}` cannot be set at this level")]
    NotAllowed {
        /// The name of the setting.
        setting: &'static str,
        /// The level that was asked for.
        level: Level,
    },
    /// The level belongs to a project, and none is open.
    #[error("no project is open")]
    NoProject,
    /// The file is a link that leads out of the project, or cannot be looked up.
    #[error(transparent)]
    Path(#[from] PathError),
    /// The file could not be changed.
    #[error(transparent)]
    Change(#[from] ChangeError),
}

/// The settings files of the user and of one project.
///
/// Every call reads or writes files, so make them in a background task. Use one value for all
/// changes: it lets one change finish before the next starts.
#[derive(Debug)]
pub struct SettingsFiles {
    user: PathBuf,
    project: Option<ProjectRoot>,
    one_at_a_time: Mutex<()>,
}

impl SettingsFiles {
    /// Uses the settings of the user, without a project.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            user: folders.settings().join("settings.toml"),
            project: None,
            one_at_a_time: Mutex::new(()),
        }
    }

    /// Adds the two levels of a project.
    #[must_use]
    pub fn with_project(self, project: ProjectRoot) -> Self {
        Self {
            project: Some(project),
            ..self
        }
    }

    /// Reads all files once.
    ///
    /// This always gives settings to work with, and changes no file. What could not be used
    /// is in [`Settings::problems`].
    #[must_use]
    pub fn read(&self) -> Settings {
        let mut layers = Vec::new();
        let mut problems = Vec::new();
        for level in [Level::User, Level::SharedProject, Level::LocalProject] {
            match self.file(level) {
                Ok(Some(file)) => match read_layer(level, &file) {
                    Ok(layer) => layers.extend(layer),
                    Err(kind) => problems.push(Problem { file, level, kind }),
                },
                Ok(None) => {}
                Err(error) => problems.push(Problem {
                    file: PathBuf::from(name_in_project(level)),
                    level,
                    kind: ProblemKind::Path(error),
                }),
            }
        }
        Settings::new(layers, problems, &ALL)
    }

    /// Writes one setting at one level.
    ///
    /// It reads the file again first and changes only this setting, so a change that a person
    /// made meanwhile stays. Read the settings again afterwards, because a higher level may
    /// still win.
    ///
    /// # Errors
    ///
    /// Returns an error when the level may not have the setting, when the file is from a
    /// newer version, or when it cannot be read or saved. The file is then as it was.
    pub fn set<T>(
        &self,
        level: Level,
        setting: &Setting<T>,
        value: &T,
    ) -> Result<Changed, SetError> {
        self.change(level, setting, Some(&setting.write(value)))
    }

    /// Takes one setting out of the file of a level, so that the next lower level counts.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`SettingsFiles::set`]. A setting that is not in the file
    /// is no error.
    pub fn reset<T>(&self, level: Level, setting: &Setting<T>) -> Result<Changed, SetError> {
        self.change(level, setting, None)
    }

    fn change<T>(
        &self,
        level: Level,
        setting: &Setting<T>,
        value: Option<&Value>,
    ) -> Result<Changed, SetError> {
        // A project may hold a setting that it cannot have. Taking it out is always fine.
        let allowed = setting.reach().allows(level) || (value.is_none() && level != Level::Default);
        if !allowed {
            return Err(SetError::NotAllowed {
                setting: setting.name(),
                level,
            });
        }
        let file = self.file(level)?.ok_or(SetError::NoProject)?;
        let (access, name) = match level {
            Level::SharedProject => (
                Access::LikeOtherFiles,
                format!("{TABLE}.{}", setting.name()),
            ),
            Level::Default | Level::User | Level::LocalProject => {
                (Access::OnlyUser, setting.name().to_owned())
            }
        };
        let _guard = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if value.is_none() && !file.exists() {
            return Ok(Changed::default());
        }
        let edit = |document: &mut DocumentMut| match value {
            Some(value) => put(document.as_table_mut(), &name, value),
            None => take(document.as_table_mut(), &name),
        };
        Ok(document::change(&file, FORMAT, access, &edit)?)
    }

    /// Finds the file of a level, or nothing when it needs a project and none is open.
    ///
    /// A file of a project never leads out of it.
    fn file(&self, level: Level) -> Result<Option<PathBuf>, PathError> {
        if level <= Level::User {
            return Ok(Some(self.user.clone()));
        }
        let project = self.project.as_ref();
        let path = project.map(|project| project.resolve(name_in_project(level)));
        Ok(path.transpose()?.map(|path| path.absolute().to_owned()))
    }
}

const fn name_in_project(level: Level) -> &'static str {
    match level {
        Level::SharedProject => "wrensmith.toml",
        Level::Default | Level::User | Level::LocalProject => ".wrensmith/settings.toml",
    }
}

fn read_layer(level: Level, file: &Path) -> Result<Option<Layer>, ProblemKind> {
    let mut document = match document::read(file, FORMAT) {
        Found::Usable(usable) => usable.document,
        Found::Missing => return Ok(None),
        Found::Broken { reason, .. } => return Err(ProblemKind::Broken(reason)),
        Found::Newer { version } => return Err(ProblemKind::Newer(version)),
        Found::Unreadable(error) => return Err(ProblemKind::Unreadable(error)),
    };
    let settings = if level == Level::SharedProject {
        match document.remove(TABLE) {
            None => return Ok(None),
            Some(item) if item.is_table_like() => item,
            Some(_) => {
                return Err(ProblemKind::Value {
                    setting: TABLE,
                    reason: ValueProblem::WrongKind(Kind::Table),
                });
            }
        }
    } else {
        document.into_item()
    };
    Ok(Some(Layer {
        level,
        file: file.to_owned(),
        settings,
    }))
}

/// Writes a value at a name such as `interface.theme`, and keeps the comments around it.
fn put(table: &mut dyn TableLike, name: &str, value: &Value) -> Result<(), String> {
    let Some((first, rest)) = name.split_once('.') else {
        match table.get_mut(name).and_then(Item::as_value_mut) {
            Some(old) => {
                let decor = old.decor().clone();
                *old = value.clone();
                *old.decor_mut() = decor;
            }
            None => {
                table.insert(name, Item::Value(value.clone()));
            }
        }
        return Ok(());
    };
    if table.get(first).is_none() {
        let mut inner = Table::new();
        // A table that only holds other tables needs no header of its own.
        inner.set_implicit(rest.contains('.'));
        table.insert(first, Item::Table(inner));
    }
    let inner = table.get_mut(first).and_then(Item::as_table_like_mut);
    put(inner.ok_or_else(|| first.to_owned())?, rest, value)
}

fn take(table: &mut dyn TableLike, name: &str) -> Result<(), String> {
    let Some((first, rest)) = name.split_once('.') else {
        table.remove(name);
        return Ok(());
    };
    match table.get_mut(first) {
        None => Ok(()),
        Some(inner) => take(
            inner.as_table_like_mut().ok_or_else(|| first.to_owned())?,
            rest,
        ),
    }
}
