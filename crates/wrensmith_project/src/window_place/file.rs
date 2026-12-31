// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, value};

use super::{Rect, WindowMode, WindowPlace};
use crate::document::{self, BrokenReason, ChangeError, Changed, Found, formats};
use crate::folders::Folders;
use crate::save::{Access, ChangeLock, StillHeld};
use wrensmith_place::ProjectRoot;

/// The list of windows in the file, with the one that changed last at the end.
const WINDOWS: &str = "window";

/// The name in an entry that says which window it is. The main window has none.
const WHICH: &str = "is";

/// What [`WHICH`] says for the About window.
const ABOUT: &str = "about";

/// What [`WHICH`] says for the window with the editor settings.
const SETTINGS: &str = "settings";

/// The windows of this many projects are remembered.
const MOST: usize = 200;

/// Whose window it is.
#[derive(Clone, Copy, Debug)]
pub enum WindowOwner<'a> {
    /// The app without a project.
    App,
    /// The About window, which belongs to no project.
    About,
    /// The window with the editor settings, which count for every project.
    Settings,
    /// A project, which is known by its folder.
    Project(&'a ProjectRoot),
}

impl WindowOwner<'_> {
    /// Returns the owner as the file has it. A folder with a name that is no Unicode has none.
    fn name(self) -> Option<Name> {
        match self {
            Self::App => Some(Name::App),
            Self::About => Some(Name::About),
            Self::Settings => Some(Name::Settings),
            Self::Project(root) => {
                root.folder().to_str()?;
                Some(Name::Folder(root.readable()))
            }
        }
    }
}

/// The owner of an entry in the file.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Name {
    App,
    About,
    Settings,
    Folder(String),
}

/// The places that the file held at one moment. Asking for one reads no file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowPlaces {
    places: Vec<(Name, WindowPlace)>,
}

impl WindowPlaces {
    /// Returns the last place of a window, or nothing when it is not known.
    #[must_use]
    pub fn get(&self, owner: WindowOwner<'_>) -> Option<&WindowPlace> {
        let name = owner.name()?;
        let mut newest = self.places.iter().rev();
        newest.find_map(|(owner, place)| (*owner == name).then_some(place))
    }
}

/// A reason why the places of windows could not be read. Windows then open where they like.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WindowFileError {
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
        source: std::io::Error,
    },
}

/// The file `windows.toml` in the data folder.
///
/// Every call reads or writes it, so make them in a background task. One change waits for the
/// other, also when that one is made by another process.
#[derive(Debug)]
pub struct WindowFile {
    path: PathBuf,
    lock: ChangeLock,
}

impl WindowFile {
    /// Names the file. This does not read it.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            path: folders.data().join("windows.toml"),
            lock: ChangeLock::new(folders, "windows"),
        }
    }

    /// Reads every place. No file is no places, and an entry that makes no sense is skipped.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn read(&self) -> Result<WindowPlaces, WindowFileError> {
        let path = self.path.clone();
        let document = match document::read(&path, formats::WINDOWS) {
            Found::Missing => return Ok(WindowPlaces::default()),
            Found::Usable(usable) => usable.document,
            Found::Broken { reason, .. } => return Err(WindowFileError::Broken { path, reason }),
            Found::Newer { version } => return Err(WindowFileError::Newer { path, version }),
            Found::Unreadable(source) => {
                return Err(WindowFileError::Unreadable { path, source });
            }
        };
        let windows = document
            .get(WINDOWS)
            .and_then(Item::as_array_of_tables)
            .into_iter()
            .flatten();
        Ok(WindowPlaces {
            places: windows
                .filter_map(|table| Some((owner(table)?, read_place(table)?)))
                .collect(),
        })
    }

    /// Remembers the place of one window, and keeps the others.
    ///
    /// A project whose folder has a name that is no Unicode is not remembered.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn save(
        &self,
        owner: WindowOwner<'_>,
        place: &WindowPlace,
    ) -> Result<Changed, ChangeError> {
        let Some(name) = owner.name() else {
            return Ok(Changed::default());
        };
        let held = self.lock.hold();
        let _held = held.map_err(|StillHeld| ChangeError::Busy(self.path.clone()))?;
        document::change(
            &self.path,
            formats::WINDOWS,
            Access::OnlyUser,
            &|document| {
                write(document, &name, place);
                Ok(())
            },
        )
    }
}

/// Moves the entry to the end with its new place, and drops the oldest ones.
fn write(document: &mut DocumentMut, name: &Name, place: &WindowPlace) {
    let item = document
        .entry(WINDOWS)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    if !item.is_array_of_tables() {
        *item = Item::ArrayOfTables(ArrayOfTables::new());
    }
    let Some(windows) = item.as_array_of_tables_mut() else {
        return;
    };
    let mut entry = Table::new();
    let mut kept = ArrayOfTables::new();
    for table in windows.iter() {
        if owner(table).as_ref() == Some(name) {
            // What a later version added to the entry stays.
            entry = table.clone();
        } else {
            kept.push(table.clone());
        }
    }
    write_place(&mut entry, name, place);
    // The order in the file follows the old positions of the tables, so forget those.
    entry.set_position(None);
    while kept.len() >= MOST {
        kept.remove(0);
    }
    kept.push(entry);
    *windows = kept;
}

/// Returns the owner of an entry. The one of the app has no `project`. A window that this
/// version does not know has no owner, so its entry stays as it is.
fn owner(table: &Table) -> Option<Name> {
    if let Some(which) = table.get(WHICH) {
        return match which.as_str() {
            Some(ABOUT) => Some(Name::About),
            Some(SETTINGS) => Some(Name::Settings),
            _ => None,
        };
    }
    match table.get("project") {
        None => Some(Name::App),
        Some(project) => project.as_str().map(|name| Name::Folder(name.to_owned())),
    }
}

fn read_place(table: &Table) -> Option<WindowPlace> {
    let screen = table.get("screen")?.as_table_like()?;
    Some(WindowPlace {
        bounds: read_rect(table)?,
        mode: match table.get("mode")?.as_str()? {
            "normal" => WindowMode::Normal,
            "maximized" => WindowMode::Maximized,
            "full_screen" => WindowMode::FullScreen,
            _ => return None,
        },
        screen_id: screen.get("id")?.as_str()?.to_owned(),
        screen_bounds: read_rect(screen)?,
    })
}

fn write_place(table: &mut Table, name: &Name, place: &WindowPlace) {
    match name {
        Name::App => {}
        Name::About => {
            table.insert(WHICH, value(ABOUT));
        }
        Name::Settings => {
            table.insert(WHICH, value(SETTINGS));
        }
        Name::Folder(folder) => {
            table.insert("project", value(folder.as_str()));
        }
    }
    table.insert(
        "mode",
        value(match place.mode {
            WindowMode::Normal => "normal",
            WindowMode::Maximized => "maximized",
            WindowMode::FullScreen => "full_screen",
        }),
    );
    write_rect(table, &place.bounds);
    if !table.get("screen").is_some_and(Item::is_table_like) {
        table.insert("screen", value(InlineTable::new()));
    }
    if let Some(screen) = table.get_mut("screen").and_then(Item::as_table_like_mut) {
        screen.insert("id", value(place.screen_id.as_str()));
        write_rect(screen, &place.screen_bounds);
    }
}

fn read_rect(table: &dyn TableLike) -> Option<Rect> {
    let number = |name| {
        let item = table.get(name)?;
        let number = item
            .as_float()
            .map(|number| number.to_string())
            .or_else(|| item.as_integer().map(|number| number.to_string()))?;
        // The text is the only way from `f64` to the nearest `f32` without a silent cast.
        number.parse::<f32>().ok()
    };
    Rect::new(
        number("x")?,
        number("y")?,
        number("width")?,
        number("height")?,
    )
}

fn write_rect(table: &mut dyn TableLike, rect: &Rect) {
    for (name, number) in [
        ("x", rect.x()),
        ("y", rect.y()),
        ("width", rect.width()),
        ("height", rect.height()),
    ] {
        // The text gives `100.1`, where a plain conversion gives `100.0999984741211`.
        let number = number.to_string().parse().unwrap_or(f64::from(number));
        table.insert(name, value(number));
    }
}
