// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, value};

use super::named::{self, NamedLayout};
use crate::document::{self, BrokenReason, ChangeError, Changed, Edit, Format, Found, formats};
use crate::folders::Folders;
use crate::save::{Access, ChangeLock, Held, StillHeld};
use crate::settings::projects::file_name;
use wrensmith_place::ProjectRoot;

/// The name in a file for the panels, as the interface writes them.
pub(crate) const PANELS: &str = "panels";

/// The name in a file for the name of a layout.
pub(super) const NAME: &str = "name";

/// Whose panels they are.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LayoutOwner {
    /// The window without a project.
    App,
    /// A project, which is known by its folder.
    Project(ProjectRoot),
}

/// Where the panels of one window were.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Layout {
    /// The layout that a person chose last, or nothing for the one that comes with the app.
    pub name: Option<String>,
    /// The panels in the words of the interface, which this crate does not read.
    pub panels: String,
}

/// A reason why a layout could not be read. The panels then stand where they usually do.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LayoutError {
    /// Nothing in the file can be used. The next change sets it aside.
    #[error("{} is broken", .path.display())]
    Broken {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        #[source]
        reason: BrokenReason,
    },
    /// A newer Wrensmith wrote the file, so it is not used or changed.
    #[error("{} has version {version}, which is newer than this Wrensmith", .path.display())]
    Newer {
        /// The file.
        path: PathBuf,
        /// The version of the file.
        version: i64,
    },
    /// The file exists and cannot be read.
    #[error("{} cannot be read", .path.display())]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
}

/// The files of the layouts, in the data folder.
///
/// Every call reads or writes one of them, so make them in a background task. One change waits
/// for the other, also when that one is made by another process.
#[derive(Debug)]
pub struct LayoutFiles {
    folder: PathBuf,
    named: PathBuf,
    lock: ChangeLock,
}

impl LayoutFiles {
    /// Names the files. This does not read them.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            folder: folders.data().join("layouts"),
            named: folders.data().join("layouts.toml"),
            lock: ChangeLock::new(folders, "layouts"),
        }
    }

    /// Reads where the panels of a window were. No file is no answer.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn read(&self, owner: &LayoutOwner) -> Result<Option<Layout>, LayoutError> {
        let document = read(&self.path(owner), formats::LAYOUT)?;
        Ok(document.and_then(|document| {
            Some(Layout {
                name: text(document.get(NAME)),
                panels: text(document.get(PANELS))?,
            })
        }))
    }

    /// Remembers where the panels of a window are.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn save(&self, owner: &LayoutOwner, layout: &Layout) -> Result<Changed, ChangeError> {
        self.change(&self.path(owner), formats::LAYOUT, &|document| {
            write(document, owner, layout);
            Ok(())
        })
    }

    /// The same as [`save`](Self::save), for a file whose panels the interface could not use. It
    /// copies the old file aside first.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read, copied or
    /// saved.
    pub fn replace(&self, owner: &LayoutOwner, layout: &Layout) -> Result<Changed, ChangeError> {
        let path = self.path(owner);
        let _held = self.hold(&path)?;
        let edit = |document: &mut DocumentMut| {
            write(document, owner, layout);
            Ok(())
        };
        document::change_unusable(&path, formats::LAYOUT, Access::OnlyUser, &edit)
    }

    /// Reads the layouts with a name, in the order of the alphabet.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn read_named(&self) -> Result<Vec<NamedLayout>, LayoutError> {
        let document = read(&self.named, formats::NAMED_LAYOUTS)?;
        Ok(document.as_ref().map_or_default(named::read))
    }

    /// Saves a layout under a name, in place of an earlier one with that name.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn save_named(&self, layout: &NamedLayout) -> Result<Changed, ChangeError> {
        self.change(&self.named, formats::NAMED_LAYOUTS, &|document| {
            named::write(document, layout);
            Ok(())
        })
    }

    /// The same as [`save_named`](Self::save_named), for a name whose panels the interface could
    /// not use. It copies the old file aside first.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read, copied or
    /// saved.
    pub fn replace_named(&self, layout: &NamedLayout) -> Result<Changed, ChangeError> {
        let _held = self.hold(&self.named)?;
        let edit = |document: &mut DocumentMut| {
            named::write(document, layout);
            Ok(())
        };
        document::change_unusable(&self.named, formats::NAMED_LAYOUTS, Access::OnlyUser, &edit)
    }

    /// Removes the layout with this name, when there is one.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn remove_named(&self, name: &str) -> Result<Changed, ChangeError> {
        self.change(&self.named, formats::NAMED_LAYOUTS, &|document| {
            named::remove(document, name);
            Ok(())
        })
    }

    fn change(&self, path: &Path, format: Format, edit: &Edit<'_>) -> Result<Changed, ChangeError> {
        let _held = self.hold(path)?;
        document::change(path, format, Access::OnlyUser, edit)
    }

    fn hold(&self, path: &Path) -> Result<Held<'_>, ChangeError> {
        let held = self.lock.hold();
        held.map_err(|StillHeld| ChangeError::Busy(path.to_owned()))
    }

    fn path(&self, owner: &LayoutOwner) -> PathBuf {
        match owner {
            // The file of a project has a dash and a hash in its name.
            LayoutOwner::App => self.folder.join("app.toml"),
            LayoutOwner::Project(root) => {
                let name = file_name(&root.readable(), root.unreadable());
                self.folder.join(name)
            }
        }
    }
}

fn write(document: &mut DocumentMut, owner: &LayoutOwner, layout: &Layout) {
    if let LayoutOwner::Project(root) = owner {
        document.insert("project", value(root.readable()));
    }
    match &layout.name {
        Some(name) => drop(document.insert(NAME, value(name.as_str()))),
        None => drop(document.remove(NAME)),
    }
    document.insert(PANELS, value(layout.panels.as_str()));
}

fn read(path: &Path, format: Format) -> Result<Option<DocumentMut>, LayoutError> {
    let path = path.to_owned();
    match document::read(&path, format) {
        Found::Missing => Ok(None),
        Found::Usable(usable) => Ok(Some(usable.document)),
        Found::Broken { reason, .. } => Err(LayoutError::Broken { path, reason }),
        Found::Newer { version } => Err(LayoutError::Newer { path, version }),
        Found::Unreadable(source) => Err(LayoutError::Unreadable { path, source }),
    }
}

pub(super) fn text(item: Option<&Item>) -> Option<String> {
    Some(item?.as_str()?.to_owned())
}
