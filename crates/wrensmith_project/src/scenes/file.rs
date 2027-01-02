// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use toml_edit::{Array, ArrayOfTables, InlineTable, Item, Table, Value, value};

use crate::Folders;
use crate::document::{self, ChangeError, Changed};
use crate::kept::{self, FIRST, ListError};
use crate::readable;
use crate::save::{Access, ChangeLock, StillHeld};

const GAMES: &str = "game";
const LEFT_CLOSED: &str = "left_closed";
const VIEWS: &str = "views";
const HIDDEN: &str = "hidden";
const LOCKED: &str = "locked";
const ASSETS: &str = "assets";
const FOLDER_IN_ASSETS: &str = "shows";
const OPEN: &str = "open";
const LOOK: &str = "look";
const SIZE: &str = "size";

/// The scenes of this many games are remembered.
const MOST: usize = 200;

/// The way to a thing in the tree of its scene: how many come before it at each level, and its name there.
pub type WayToThing = Vec<(u32, String)>;

/// What a person hid or locked in a scene while they work.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HiddenOrLocked {
    /// The things that the 3D view does not show.
    pub hidden: Vec<WayToThing>,
    /// The things that the mouse does not find.
    pub locked: Vec<WayToThing>,
}

/// How a person left the panel with the files of a game.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssetsView {
    /// The folder that it shows, seen from `assets` and with `/` between the names. Empty for `assets` itself.
    pub folder: String,
    /// The folders whose row is open in the tree.
    pub open: BTreeSet<String>,
    /// How the files look.
    pub look: AssetsLook,
    /// How large the pictures are.
    pub size: PictureSize,
}

/// How the files of a game look in their panel.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum AssetsLook {
    /// A picture of each file with its name.
    #[default]
    Pictures,
    /// A row for each file, with what the disk says of it.
    List,
    /// The names alone, with as many beside each other as fit.
    Compact,
}

impl AssetsLook {
    const fn name(self) -> &'static str {
        match self {
            Self::Pictures => "pictures",
            Self::List => "list",
            Self::Compact => "compact",
        }
    }

    /// Takes the usual look for a name that this version does not know.
    fn named(name: &str) -> Self {
        let all = [Self::Pictures, Self::List, Self::Compact];
        let mut all = all.into_iter();
        all.find(|look| look.name() == name).unwrap_or_default()
    }
}

/// How large the pictures of the files are.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum PictureSize {
    /// Many of them fit.
    Small,
    /// The usual size.
    #[default]
    Medium,
    /// Large enough for models that look alike.
    Large,
}

impl PictureSize {
    const fn name(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    /// Takes the usual size for a name that this version does not know.
    fn named(name: &str) -> Self {
        let mut all = [Self::Small, Self::Medium, Self::Large].into_iter();
        all.find(|size| size.name() == name).unwrap_or_default()
    }
}

/// The file `scenes.toml` in the data folder.
///
/// It has the scenes that ended the 3D view, and that stay closed until the person opens them again. It also has what the person hid or locked in a scene, and how they
/// left the panel with the files.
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
        let own = self.read(game)?;
        Ok(own.as_ref().map_or_else(BTreeSet::new, scenes_of))
    }

    /// Returns what the person hid or locked in each scene of a game.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn hidden_or_locked(
        &self,
        game: &Path,
    ) -> Result<BTreeMap<String, HiddenOrLocked>, ListError> {
        let own = self.read(game)?;
        let views = own.as_ref().and_then(|own| own.get(VIEWS)?.as_table());
        let views = views.into_iter().flatten().map(|(scene, view)| {
            let things = HiddenOrLocked {
                hidden: ways(view, HIDDEN),
                locked: ways(view, LOCKED),
            };
            (scene.to_owned(), things)
        });
        Ok(views.collect())
    }

    /// Returns how the person left the panel with the files of a game. Nothing when they never changed it.
    ///
    /// # Errors
    ///
    /// Returns an error when there is a file and nothing in it can be used.
    pub fn assets_view(&self, game: &Path) -> Result<Option<AssetsView>, ListError> {
        let own = self.read(game)?;
        let view = own.as_ref().and_then(|own| own.get(ASSETS)?.as_table());
        Ok(view.map(|view| {
            let open = view.get(OPEN).and_then(Item::as_array);
            let open = open.into_iter().flatten().filter_map(Value::as_str);
            let folder = view.get(FOLDER_IN_ASSETS).and_then(Item::as_str);
            let look = view.get(LOOK).and_then(Item::as_str);
            let size = view.get(SIZE).and_then(Item::as_str);
            AssetsView {
                folder: folder.unwrap_or_default().to_owned(),
                open: open.map(ToOwned::to_owned).collect(),
                look: look.map_or_default(AssetsLook::named),
                size: size.map_or_default(PictureSize::named),
            }
        }))
    }

    /// Keeps how the person left that panel.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn keep_assets_view(&self, game: &Path, view: &AssetsView) -> Result<Changed, ChangeError> {
        self.change(game, &|own| {
            let mut table = Table::new();
            table.insert(FOLDER_IN_ASSETS, value(view.folder.as_str()));
            table.insert(OPEN, value(view.open.iter().collect::<Array>()));
            table.insert(LOOK, value(view.look.name()));
            table.insert(SIZE, value(view.size.name()));
            own.insert(ASSETS, Item::Table(table));
        })
    }

    /// Returns the entry of a game.
    fn read(&self, game: &Path) -> Result<Option<Table>, ListError> {
        let (Some(document), Some(game)) = (kept::read(&self.path, FIRST)?, name(game)) else {
            return Ok(None);
        };
        let games = document.get(GAMES).and_then(Item::as_array_of_tables);
        let mut games = games.into_iter().flatten();
        Ok(games.find(|it| folder_of(it) == Some(&game)).cloned())
    }

    /// Keeps what the person hid or locked in a scene, in place of what was kept before.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is from a newer version, or cannot be read or saved.
    pub fn keep_hidden_or_locked(
        &self,
        game: &Path,
        scene: &str,
        things: &HiddenOrLocked,
    ) -> Result<Changed, ChangeError> {
        self.change(game, &|own| {
            let old = own.remove(VIEWS).and_then(|old| old.into_table().ok());
            let mut views = old.unwrap_or_default();
            views.remove(scene);
            if *things != HiddenOrLocked::default() {
                let mut of_scene = InlineTable::new();
                of_scene.insert(HIDDEN, array(&things.hidden));
                of_scene.insert(LOCKED, array(&things.locked));
                views.insert(scene, value(of_scene));
            }
            if !views.is_empty() {
                own.insert(VIEWS, Item::Table(views));
            }
        })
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
        self.change(game, &|own| {
            let mut scenes = scenes_of(own);
            if is_closed {
                scenes.insert(scene.to_owned());
            } else {
                scenes.remove(scene);
            }
            if scenes.is_empty() {
                own.remove(LEFT_CLOSED);
            } else {
                own.insert(LEFT_CLOSED, value(scenes.iter().collect::<Array>()));
            }
        })
    }

    /// Changes the entry of a game, which is gone when nothing is in it any more.
    fn change(&self, game: &Path, change: &dyn Fn(&mut Table)) -> Result<Changed, ChangeError> {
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
            change(&mut own);
            if [LEFT_CLOSED, VIEWS, ASSETS]
                .iter()
                .any(|key| own.contains_key(key))
            {
                own.insert("folder", value(game.as_str()));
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

/// Writes each way as `[0, "House", 2, "Door"]`.
fn array(ways: &[WayToThing]) -> Value {
    let way = |way: &WayToThing| {
        let mut array = Array::new();
        for (before, name) in way {
            array.push(i64::from(*before));
            array.push(name.as_str());
        }
        array
    };
    Value::Array(ways.iter().map(way).collect())
}

/// Reads the ways. One that makes no sense is left out.
fn ways(scene: &Item, key: &str) -> Vec<WayToThing> {
    let ways = scene.get(key).and_then(Item::as_array);
    let way = |way: &Value| {
        let way: Vec<&Value> = way.as_array()?.iter().collect();
        let steps = way.chunks(2).map(|step| match step {
            [before, name] => {
                let before = u32::try_from(before.as_integer()?).ok()?;
                Some((before, name.as_str()?.to_owned()))
            }
            _ => None,
        });
        steps.collect()
    };
    ways.into_iter().flatten().filter_map(way).collect()
}
