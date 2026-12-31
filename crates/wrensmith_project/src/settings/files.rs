// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;

use toml_edit::{DocumentMut, Item, Table, TableLike, Value, value};

use super::projects::{self, ProjectFile};
use super::setting::{Check, Layer, Setting, Settings};
use super::{
    ALL, Kind, Level, Place, Problem, ProblemKind, Shortcut, ValueMark, ValueProblem, shortcuts,
};
use crate::document::{self, ChangeError, Changed, Format, Found, formats};
use crate::folders::Folders;
use crate::save::{Access, ChangeLock, StillHeld};
use wrensmith_place::{PathError, ProjectRoot};

/// The shared settings of a project stand in this file, which holds more than settings.
const SHARED: &str = "wrensmith.toml";

/// The table of the settings in that file.
const TABLE: &str = "settings";

/// A reason why a setting was not changed. The file is still as it was.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SetError {
    /// The place may not have this setting.
    #[error("`{setting}` cannot be set at this level")]
    NotAllowed {
        /// The name of the setting.
        setting: &'static str,
        /// The level that was asked for.
        level: Level,
    },
    /// The file is a link that leads out of the project, or cannot be looked up.
    #[error(transparent)]
    Path(#[from] PathError),
    /// The file could not be changed.
    #[error(transparent)]
    Change(#[from] ChangeError),
}

/// The settings files of the user, for the app and all its projects.
///
/// The app needs one value, which every window shares. A project is an argument, so no
/// project has an own view of the user's file. Every call reads or writes files, so make them
/// in a background task. One change waits for the other, also when another process makes it.
#[derive(Debug)]
pub struct SettingsFiles {
    folder: PathBuf,
    lock: ChangeLock,
}

/// A file and how it is kept.
pub(super) struct Target {
    pub(super) file: PathBuf,
    format: Format,
    access: Access,
}

impl SettingsFiles {
    /// Names the files. This does not read them.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            folder: folders.settings().to_owned(),
            lock: ChangeLock::new(folders, "settings"),
        }
    }

    /// Reads the settings of the user, and those of a project when there is one.
    ///
    /// This always gives settings to work with, and changes no file. What could not be used
    /// is in [`Settings::problems`].
    #[must_use]
    pub fn read(&self, project: Option<&ProjectRoot>) -> Settings {
        self.read_known(project, &ALL)
    }

    /// Reads the files, and looks for problems in these settings.
    pub(super) fn read_known(
        &self,
        project: Option<&ProjectRoot>,
        known: &[&dyn Check],
    ) -> Settings {
        let mut places = vec![Place::User];
        if let Some(project) = project {
            places.extend([Place::SharedProject(project), Place::LocalProject(project)]);
        }
        let mut layers = Vec::new();
        let mut problems = Vec::new();
        for place in places {
            let level = place.level();
            match self.target(place) {
                Ok(target) => match read_layer(level, &target) {
                    Ok(layer) => layers.extend(layer),
                    Err(kind) => problems.push(Problem {
                        file: target.file,
                        level,
                        kind,
                    }),
                },
                Err(error) => problems.push(Problem {
                    // Only the shared file can be a link that leads away.
                    file: project.map_or_else(
                        || PathBuf::from(SHARED),
                        |project| project.folder().join(SHARED),
                    ),
                    level,
                    kind: ProblemKind::Path(error),
                }),
            }
        }
        Settings::new(layers, problems, known)
    }

    /// Writes one setting in one place.
    ///
    /// It reads the file again first and changes only this setting, so a change that a person
    /// made meanwhile stays. Read the settings again afterwards, because a higher level may
    /// still win.
    ///
    /// # Errors
    ///
    /// Returns an error when the place may not have the setting, when the file is from a
    /// newer version, or when it cannot be read or saved. The file is then as it was.
    pub fn set<T>(
        &self,
        place: Place<'_>,
        setting: &Setting<T>,
        value: &T,
    ) -> Result<Changed, SetError> {
        let level = place.level();
        if !setting.reach().allows(level) {
            return Err(SetError::NotAllowed {
                setting: setting.name(),
                level,
            });
        }
        self.change(place, setting, Some(&setting.write(value)))
    }

    /// Takes one setting out of the file of a place, so that the next lower level counts.
    ///
    /// This also works for a setting that the place may not have, to repair a project.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`SettingsFiles::set`]. A setting that is not in the file
    /// is no error.
    pub fn reset<T>(&self, place: Place<'_>, setting: &Setting<T>) -> Result<Changed, SetError> {
        self.change(place, setting, None)
    }

    /// Writes several shortcuts of the user in one step, so that all of them change or none.
    ///
    /// Each one has the permanent name of its command. [`Shortcut::Ours`] takes it out of the file. Every
    /// other name in the file stays, also one that this app does not know.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`SettingsFiles::set`]. The file is then as it was.
    pub fn set_shortcuts(&self, changes: &[(&str, Shortcut)]) -> Result<Changed, SetError> {
        let changes: Vec<_> = changes
            .iter()
            .map(|(command, shortcut)| (*command, shortcuts::write(shortcut)))
            .collect();
        let adds = changes.iter().any(|(_, value)| value.is_some());
        self.change_file(Place::User, adds, &|document| {
            let settings = document.as_table_mut();
            let is_table = |item: &Item| item.is_table_like();
            if !adds && !settings.get(shortcuts::TABLE).is_some_and(is_table) {
                // Something else stands there, and nobody wants a shortcut in it any more.
                settings.remove(shortcuts::TABLE);
                return Ok(());
            }
            let table = settings
                .entry(shortcuts::TABLE)
                .or_insert_with(toml_edit::table);
            let table = table.as_table_like_mut();
            let table = table.ok_or_else(|| shortcuts::TABLE.to_owned())?;
            for (command, value) in &changes {
                match value {
                    Some(value) => put_here(table, command, value),
                    None => drop(table.remove(command)),
                }
            }
            Ok(())
        })
    }

    /// Returns the settings file of the user, to follow or to show it. It does not have to be there.
    #[must_use]
    pub fn user_file(&self) -> PathBuf {
        self.folder.join("settings.toml")
    }

    /// Lists the settings files of projects on this computer, with the folder of each.
    ///
    /// When a project moves, it starts without its settings on this computer, and the old file
    /// stays. This finds such files, so that the user can decide what happens to them.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder is there and cannot be read.
    pub fn projects(&self) -> io::Result<Vec<ProjectFile>> {
        projects::list(&self.project_folder())
    }

    fn project_folder(&self) -> PathBuf {
        self.folder.join("projects")
    }

    fn change<T>(
        &self,
        place: Place<'_>,
        setting: &Setting<T>,
        value: Option<&Value>,
    ) -> Result<Changed, SetError> {
        let name = match place {
            Place::SharedProject(_) => format!("{TABLE}.{}", setting.name()),
            Place::User | Place::LocalProject(_) => setting.name().to_owned(),
        };
        self.change_file(place, value.is_some(), &|document| match value {
            Some(value) => put(document.as_table_mut(), &name, value),
            None => take(document.as_table_mut(), &name),
        })
    }

    /// Changes the file of a place in one step. Without `adds` no file is made for it.
    fn change_file(
        &self,
        place: Place<'_>,
        adds: bool,
        edit: &dyn Fn(&mut DocumentMut) -> Result<(), String>,
    ) -> Result<Changed, SetError> {
        let Target {
            file,
            format,
            access,
        } = self.target(place)?;
        let held = self.lock.hold();
        let _held = held.map_err(|StillHeld| ChangeError::Busy(file.clone()))?;
        if !adds && !file.exists() {
            return Ok(Changed::default());
        }
        let edit = |document: &mut DocumentMut| {
            if let Place::LocalProject(project) = place {
                name_project(document, project);
            }
            edit(document)
        };
        Ok(document::change(&file, format, access, &edit)?)
    }

    /// Finds the file of a place. The shared file never leads out of its project.
    pub(super) fn target(&self, place: Place<'_>) -> Result<Target, PathError> {
        Ok(match place {
            Place::User => Target {
                file: self.user_file(),
                format: formats::SETTINGS,
                access: Access::OnlyUser,
            },
            Place::SharedProject(project) => Target {
                file: project.resolve(SHARED)?.absolute().to_owned(),
                format: formats::PROJECT,
                access: Access::LikeOtherFiles,
            },
            Place::LocalProject(project) => Target {
                file: self.project_folder().join(projects::file_name(
                    &project.readable(),
                    project.unreadable(),
                )),
                format: formats::SETTINGS,
                access: Access::OnlyUser,
            },
        })
    }
}

/// Writes which project a file belongs to, because its name does not say it.
fn name_project(document: &mut DocumentMut, project: &ProjectRoot) {
    let folder = project.readable();
    let known = document.get(projects::PROJECT).and_then(Item::as_str);
    if known != Some(folder.as_str()) {
        document.insert(projects::PROJECT, value(folder));
    }
}

fn read_layer(level: Level, target: &Target) -> Result<Option<Layer>, ProblemKind> {
    let mut document = match document::read(&target.file, target.format) {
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
            Some(item) => {
                return Err(ProblemKind::Value {
                    setting: TABLE,
                    reason: ValueProblem::WrongKind(Kind::Table),
                    mark: ValueMark::of(&item),
                });
            }
        }
    } else {
        document.into_item()
    };
    Ok(Some(Layer {
        level,
        file: target.file.clone(),
        settings,
    }))
}

/// Writes a value at a name such as `interface.theme`, and keeps the comments around it.
fn put(table: &mut dyn TableLike, name: &str, value: &Value) -> Result<(), String> {
    let Some((first, rest)) = name.split_once('.') else {
        put_here(table, name, value);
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

fn put_here(table: &mut dyn TableLike, name: &str, value: &Value) {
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
