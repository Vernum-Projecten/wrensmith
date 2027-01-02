// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Shows changed files in a game that somebody works on, also when Bevy does not watch the files.
//!
//! The feature `file_watcher` of Bevy changes `bevy_asset`, so Cargo would build nearly all of Bevy a second time for it,
//! and it depends on news that each system can lose. This looks at the files instead. Only a variable switches it on, which
//! Wrensmith sets when it starts a game. Without it nothing here runs.
//!
//! It reads the time and the size of a file and never holds one open. A change that leaves both the same is not seen. Parts
//! of a model count with the file of the model, so a `.bin` beside it shows when that one is written too.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bevy::app::{App, SpawnScene};
use bevy::asset::{AssetPath, AssetPlugin, AssetServer, Assets, ReflectAsset};
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::scene::ScenePatch;
use tracing::{debug, warn};

use crate::reload::flat_of;

/// Any value switches it on.
pub(crate) const VARIABLE: &str = "WRENSMITH_FOLLOW";

/// How long to wait between two looks.
const WAIT: Duration = Duration::from_millis(250);

/// A look at very many files is a small part of the time all the same.
const PART: u32 = 20;

/// Tells which files changed. The thread that looks at them ends when this goes.
#[derive(Resource)]
struct Follows {
    changed: Mutex<Receiver<Vec<PathBuf>>>,
    _ends: Mutex<Sender<()>>,
}

/// Whether changed files show, so that the things of a scene have to note where they come from.
pub(crate) fn follows(world: &World) -> bool {
    world.contains_resource::<Follows>() || world.resource::<AssetServer>().watching_for_changes()
}

/// Begins to look at the files of the game, in a thread of its own.
pub(crate) fn start(app: &mut App) {
    if !app.is_plugin_added::<AssetPlugin>() {
        warn!("changed files do not show, because BsnPlugin has to come after DefaultPlugins");
        return;
    }
    let plugins = app.get_added_plugins::<AssetPlugin>();
    let Some(assets) = plugins.first() else {
        return;
    };
    let Some(folder) = folder_of_the_game() else {
        return;
    };
    let folder = folder.join(&assets.file_path);
    let ((tell, told), (ends, end)) = (channel(), channel());
    let looks = thread::Builder::new()
        .name("changed files".into())
        .spawn(move || look_again_and_again(&folder, &tell, &end));
    match looks {
        Ok(_) => {
            app.insert_resource(Follows {
                changed: Mutex::new(told),
                _ends: Mutex::new(ends),
            });
            app.add_systems(SpawnScene, load_again);
        }
        Err(error) => {
            warn!("changed files do not show, because the system gives no thread: {error}");
        }
    }
}

/// Returns the folder that Bevy begins at. In a browser there is none.
#[cfg(not(target_arch = "wasm32"))]
#[expect(clippy::unnecessary_wraps, reason = "a browser has no folder")]
fn folder_of_the_game() -> Option<PathBuf> {
    Some(bevy::asset::io::file::FileAssetReader::get_base_path())
}

#[cfg(target_arch = "wasm32")]
const fn folder_of_the_game() -> Option<PathBuf> {
    None
}

/// The time and the size of each file.
type Files = HashMap<PathBuf, (Option<SystemTime>, u64)>;

fn look_again_and_again(folder: &Path, tell: &Sender<Vec<PathBuf>>, end: &Receiver<()>) {
    let mut shown = look(folder);
    let mut last = shown.clone();
    let mut took = Duration::ZERO;
    // Nobody sends anything, so the other answer is the end of the game.
    while end.recv_timeout(WAIT.max(took.saturating_mul(PART))) == Err(RecvTimeoutError::Timeout) {
        let begun = Instant::now();
        let now = look(folder);
        took = begun.elapsed();
        // One that is still being written waits until two looks find the same.
        let changed: Vec<_> = now
            .iter()
            .filter(|(path, stamp)| {
                last.get(*path) == Some(stamp) && shown.get(*path) != Some(stamp)
            })
            .map(|(path, stamp)| (path.clone(), *stamp))
            .collect();
        last = now;
        if changed.is_empty() {
            continue;
        }
        let paths = changed.iter().map(|(path, _)| path.clone()).collect();
        shown.extend(changed);
        if tell.send(paths).is_err() {
            // The game ended.
            return;
        }
    }
}

fn look(folder: &Path) -> Files {
    let mut files = Files::new();
    let mut waits = vec![folder.to_owned()];
    while let Some(next) = waits.pop() {
        for entry in fs::read_dir(next).into_iter().flatten().flatten() {
            let path = entry.path();
            // A link to a folder is left out, because it can lead back to itself.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                waits.push(path);
            } else if let Ok(about) = fs::metadata(&path)
                && about.is_file()
                && let Ok(inside) = path.strip_prefix(folder)
            {
                files.insert(inside.to_owned(), (about.modified().ok(), about.len()));
            }
        }
    }
    files
}

fn load_again(world: &mut World) {
    let changed: HashSet<AssetPath<'static>> = {
        let told = world.resource::<Follows>().changed.lock();
        let told = told.unwrap_or_else(PoisonError::into_inner);
        told.try_iter().flatten().map(AssetPath::from).collect()
    };
    if changed.is_empty() {
        return;
    }
    let server = world.resource::<AssetServer>();
    let mut again = changed.clone();
    // Bevy notes which file is made of which others only while it watches.
    for (id, patch) in world.resource::<Assets<ScenePatch>>().iter() {
        let flat = patch.resolved.as_ref().and_then(|it| flat_of(&it.scene));
        if flat.is_some_and(|flat| flat.needs.iter().any(|path| changed.contains(path)))
            && let Some(path) = server.get_path(id)
        {
            again.insert(path.into_owned());
        }
    }
    // It also forgets then that a part of a model is there, when nobody holds the model itself.
    let registry = world.resource::<AppTypeRegistry>().read();
    let mut models = HashSet::new();
    for (_, assets) in registry.iter_with_data::<ReflectAsset>() {
        // A type can be known although its plugin is missing, and then nobody holds such files.
        let held = world.components().get_id(assets.assets_resource_type_id());
        if held.is_some_and(|held| world.contains_resource_by_id(held)) {
            for id in assets.ids(world) {
                let path = server.get_path(id).filter(|path| path.label().is_some());
                if let Some(path) = path
                    && changed.contains(&path.without_label().into_owned())
                    && models.insert(path.without_label().into_owned())
                {
                    again.insert(path.into_owned());
                }
            }
        }
    }
    // Each is loaded by itself, so the order is no matter.
    let again: Vec<_> = again.into_iter().collect();
    for path in again {
        debug!("{path} changed");
        server.reload(path);
    }
}
