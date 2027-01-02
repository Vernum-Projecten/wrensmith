// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use jiff::{Timestamp, Unit};
use semver::Version;
use toml_edit::{ArrayOfTables, Datetime, Item, Table, value};

use super::place::{self, ProjectPlace};
use crate::Folders;
use crate::Foreign;
use crate::document::{self, ChangeError, Changed};
use crate::kept::{self, FIRST, ListError};
use crate::save::{Access, ChangeLock, StillHeld};
use wrensmith_place::ProjectRoot;

/// The list in the file, with the project that was opened last at the end.
const PROJECTS: &str = "project";

/// The version of our library that the person does not want in a project.
const REFUSED: &str = "refused_library";

/// Whether it is the last project that the person made in the app.
const MADE: &str = "made";

/// This many projects are remembered. Menus show fewer.
const MOST: usize = 100;

/// A project that was opened before.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecentProject {
    /// Its folder, as a person writes it.
    pub folder: Foreign<PathBuf>,
    /// What people called the game when it was opened last. It comes from the project.
    pub name: Foreign<String>,
    /// The package of that game.
    pub package: Foreign<String>,
    /// When it was opened last, or nothing when the file does not say it.
    pub opened: Option<Timestamp>,
    /// Whether it is the last one that the person made in the app.
    pub is_made_here: bool,
}

impl RecentProject {
    /// Looks whether the folder is there now.
    ///
    /// This waits when the folder is on a network drive that does not answer. So show the list
    /// first, and then ask for each project in a background task of its own.
    #[must_use]
    pub fn place(&self) -> ProjectPlace {
        place::look(self.folder.raw())
    }
}

/// The file `recent.toml` in the data folder.
///
/// Every call reads or writes it, so make them in a background task. One change waits for the
/// other, also when another window or another app makes it.
#[derive(Debug)]
pub struct RecentFile {
    path: PathBuf,
    lock: ChangeLock,
}

impl RecentFile {
    /// Names the file. This does not read it.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            path: folders.data().join("recent.toml"),
            lock: ChangeLock::new(folders, "recent"),
        }
    }

    /// Reads the list, with the project that was opened last at the start.
    ///
    /// It looks at no folder of a project, so it is fast. No file is an empty list, and an entry
    /// that makes no sense is left out.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn read(&self) -> Result<Vec<RecentProject>, ListError> {
        let Some(document) = kept::read(&self.path, FIRST)? else {
            return Ok(Vec::new());
        };
        let projects = document.get(PROJECTS).and_then(Item::as_array_of_tables);
        let mut projects: Vec<RecentProject> =
            projects.into_iter().flatten().filter_map(entry).collect();
        // The order in the file counts and not the time, because a clock can go back.
        projects.reverse();
        Ok(projects)
    }

    /// Puts a project at the start of the list, with the package of its game and what people call that.
    /// `now` is the time of the clock.
    ///
    /// A project whose folder has a name that is no Unicode is not remembered.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn opened(
        &self,
        root: &ProjectRoot,
        package: &str,
        title: &str,
        now: Timestamp,
    ) -> Result<Changed, ChangeError> {
        self.put_first(root, package, title, now, false)
    }

    /// Does the same as [`Self::opened`] for a project that the person just made in the app.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn made(
        &self,
        root: &ProjectRoot,
        package: &str,
        title: &str,
        now: Timestamp,
    ) -> Result<Changed, ChangeError> {
        self.put_first(root, package, title, now, true)
    }

    fn put_first(
        &self,
        root: &ProjectRoot,
        package: &str,
        title: &str,
        now: Timestamp,
        is_made: bool,
    ) -> Result<Changed, ChangeError> {
        if root.unreadable().is_some() {
            return Ok(Changed::default());
        }
        let folder = root.readable();
        let opened = now
            .round(Unit::Second)
            .unwrap_or(now)
            .to_string()
            .parse::<Datetime>();
        self.change(&|projects| {
            let mut kept: Vec<Table> = projects
                .iter()
                .filter(|table| folder_of(table).is_none_or(|other| !is_same(root, other)))
                .cloned()
                .collect();
            if is_made {
                // Only the last one says where the next one belongs, in whatever order they open.
                for other in &mut kept {
                    other.remove(MADE);
                }
            }
            let mut new = projects
                .iter()
                .find(|table| folder_of(table) == Some(&folder))
                .cloned()
                // What a later version added to the entry stays.
                .unwrap_or_default();
            new.insert("folder", value(folder.as_str()));
            new.insert("name", value(package));
            if title == package {
                new.remove("title");
            } else {
                new.insert("title", value(title));
            }
            match &opened {
                Ok(opened) => drop(new.insert("opened", value(*opened))),
                // A year that TOML cannot write. The place in the list still tells the order.
                Err(_) => drop(new.remove("opened")),
            }
            if is_made {
                new.insert(MADE, value(true));
            }
            kept.push(new);
            let too_many = kept.len().saturating_sub(MOST);
            kept.drain(..too_many);
            kept
        })
    }

    /// Takes a project out of the list. The project itself stays as it is.
    ///
    /// `folder` is [`RecentProject::folder`], also when it is gone.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn remove(&self, folder: &Path) -> Result<Changed, ChangeError> {
        self.change(&|projects| {
            projects
                .iter()
                .filter(|table| folder_of(table).map(Path::new) != Some(folder))
                .cloned()
                .collect()
        })
    }

    /// Remembers that the person does not want this version of our library in a project.
    ///
    /// A project that is not in the list stays out of it.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn refuse_library(
        &self,
        root: &ProjectRoot,
        version: &Version,
    ) -> Result<Changed, ChangeError> {
        self.change(&|projects| {
            let mut kept: Vec<Table> = projects.iter().cloned().collect();
            let is_it = |table: &&mut Table| folder_of(table).is_some_and(|it| is_same(root, it));
            if let Some(table) = kept.iter_mut().find(is_it) {
                table.insert(REFUSED, value(version.to_string()));
            }
            kept
        })
    }

    /// Returns the version of our library that the person does not want in a project.
    #[must_use]
    pub fn refused_library(&self, root: &ProjectRoot) -> Option<Version> {
        let document = kept::read(&self.path, FIRST).ok()??;
        let mut projects = document.get(PROJECTS)?.as_array_of_tables()?.iter();
        let is_it = |table: &&Table| folder_of(table).is_some_and(|it| is_same(root, it));
        projects.find(is_it)?.get(REFUSED)?.as_str()?.parse().ok()
    }

    fn change(&self, edit: &dyn Fn(&ArrayOfTables) -> Vec<Table>) -> Result<Changed, ChangeError> {
        let held = self.lock.hold();
        let _held = held.map_err(|StillHeld| ChangeError::Busy(self.path.clone()))?;
        document::change(&self.path, FIRST, Access::OnlyUser, &|document| {
            let item = document
                .entry(PROJECTS)
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            let empty = ArrayOfTables::new();
            let mut projects = ArrayOfTables::new();
            for mut table in edit(item.as_array_of_tables().unwrap_or(&empty)) {
                // The order in the file follows the old positions of the tables, so forget those.
                table.set_position(None);
                projects.push(table);
            }
            *item = Item::ArrayOfTables(projects);
            Ok(())
        })
    }
}

fn folder_of(table: &Table) -> Option<&str> {
    table.get("folder")?.as_str()
}

/// Whether an entry names the folder of this project, also when it does so in another way.
fn is_same(root: &ProjectRoot, other: &str) -> bool {
    // Only a path that differs in capitals or a link can mean the same folder, so a disk that
    // does not answer is not asked for every entry.
    let end = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    };
    let other = Path::new(other);
    if other == Path::new(&root.readable()) {
        return true;
    }
    end(other) == end(root.folder())
        && other
            .canonicalize()
            .is_ok_and(|other| other == root.folder())
}

fn entry(table: &Table) -> Option<RecentProject> {
    let folder = PathBuf::from(folder_of(table)?);
    let text = |key| Some(table.get(key)?.as_str()?.to_owned());
    let package = text("name").unwrap_or_else(|| {
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        name.to_string_lossy().into_owned()
    });
    Some(RecentProject {
        name: text("title").unwrap_or_else(|| package.clone()).into(),
        package: package.into(),
        opened: table
            .get("opened")
            .and_then(Item::as_datetime)
            .and_then(|opened| opened.to_string().parse().ok()),
        is_made_here: table.get(MADE).and_then(Item::as_bool) == Some(true),
        folder: folder.into(),
    })
}
