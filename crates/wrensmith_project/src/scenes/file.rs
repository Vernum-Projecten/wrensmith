// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use toml_edit::{Array, ArrayOfTables, Item, Table, value};

use crate::document::{self, ChangeError, Changed};
use crate::folders::Folders;
use crate::kept::{self, FIRST, ListError};
use crate::readable;
use crate::save::{Access, ChangeLock, StillHeld};

const GAMES: &str = "game";
const LEFT_CLOSED: &str = "left_closed";

/// The scenes of this many games are remembered.
const MOST: usize = 200;

/// The file `scenes.toml` in the data folder. It has the scenes that ended the 3D view, and that
/// stay closed until the person opens them again.
///
/// Every call reads or writes it, so make them in a background task. One change waits for the
/// other, also when another window or another app makes it.
#[derive(Debug)]
pub struct SceneFile {
    path: PathBuf,
    lock: ChangeLock,
}

impl SceneFile {
    /// Names the file. This does not read it.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            path: folders.data().join("scenes.toml"),
            lock: ChangeLock::new(folders, "scenes"),
        }
    }

    /// Returns the scenes of a game that stay closed. `game` is the folder with its `Cargo.toml`.
    ///
    /// No file is no scenes, and an entry that makes no sense is left out.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn left_closed(&self, game: &Path) -> Result<BTreeSet<String>, ListError> {
        let Some(document) = kept::read(&self.path, FIRST)? else {
            return Ok(BTreeSet::new());
        };
        let games = document.get(GAMES).and_then(Item::as_array_of_tables);
        let mut games = games.into_iter().flatten();
        let own = name(game).and_then(|game| games.find(|it| folder_of(it) == Some(&game)));
        Ok(own.map_or_else(BTreeSet::new, scenes_of))
    }

    /// Notes that a scene stays closed, or that it may open again.
    ///
    /// A game whose folder has a name that is no Unicode is not remembered.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn leave_closed(
        &self,
        game: &Path,
        scene: &str,
        is_closed: bool,
    ) -> Result<Changed, ChangeError> {
        let Some(game) = name(game) else {
            return Ok(Changed::default());
        };
        let held = self.lock.hold();
        let _held = held.map_err(|StillHeld| ChangeError::Busy(self.path.clone()))?;
        document::change(&self.path, FIRST, Access::OnlyUser, &|document| {
            let item = document
                .entry(GAMES)
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            let empty = ArrayOfTables::new();
            let games = item.as_array_of_tables().unwrap_or(&empty);
            let (own, mut kept): (Vec<Table>, Vec<Table>) = games
                .iter()
                .cloned()
                .partition(|table| folder_of(table) == Some(&game));
            // What a later version added to the entry stays.
            let mut own = own.into_iter().next().unwrap_or_default();
            let mut scenes = scenes_of(&own);
            if is_closed {
                scenes.insert(scene.to_owned());
            } else {
                scenes.remove(scene);
            }
            if !scenes.is_empty() {
                own.insert("folder", value(game.as_str()));
                own.insert(LEFT_CLOSED, value(scenes.iter().collect::<Array>()));
                kept.push(own);
            }
            let too_many = kept.len().saturating_sub(MOST);
            kept.drain(..too_many);
            let mut games = ArrayOfTables::new();
            for mut table in kept {
                // The order in the file follows the old positions of the tables, so forget those.
                table.set_position(None);
                games.push(table);
            }
            *item = Item::ArrayOfTables(games);
            Ok(())
        })
    }
}

fn name(game: &Path) -> Option<String> {
    Some(readable(game).to_str()?.to_owned())
}

fn folder_of(table: &Table) -> Option<&String> {
    match table.get("folder")?.as_value()? {
        toml_edit::Value::String(folder) => Some(folder.value()),
        _ => None,
    }
}

fn scenes_of(table: &Table) -> BTreeSet<String> {
    let scenes = table.get(LEFT_CLOSED).and_then(Item::as_array);
    let scenes = scenes.into_iter().flatten();
    scenes
        .filter_map(|scene| Some(scene.as_str()?.to_owned()))
        .collect()
}
