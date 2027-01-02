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
use bevy::asset::io::AssetSourceId;
use bevy::asset::{
    AssetLoadFailedEvent, AssetPath, AssetPlugin, AssetServer, Assets, Handle, LoadedUntypedAsset,
    ReflectAsset,
};
use bevy::ecs::change_detection::Mut;
use bevy::ecs::message::{MessageCursor, Messages};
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

/// A look at many files is a small part of the time all the same.
const PART: u32 = 20;

/// The longest wait, for a slow disk or very many files.
const LONGEST: Duration = Duration::from_secs(5);

/// Tells which files changed. The thread that looks at them ends when this goes.
#[derive(Resource)]
struct Follows {
    changed: Mutex<Receiver<Vec<PathBuf>>>,
    /// The scenes that could not be loaded since the last change.
    failed: HashSet<AssetPath<'static>>,
    reads: MessageCursor<AssetLoadFailedEvent<ScenePatch>>,
    /// The models of which the game itself holds only parts. So the next change finds them in use.
    models: HashMap<AssetPath<'static>, Handle<LoadedUntypedAsset>>,
    _ends: Mutex<Sender<()>>,
}

/// Whether changed files show, so that the things of a scene have to note where they come from.
pub(crate) fn follows(world: &World) -> bool {
    world.contains_resource::<Follows>() || world.resource::<AssetServer>().watching_for_changes()
}

/// Begins to look at the files of the game, in a thread of its own.
pub(crate) fn start(app: &mut App) {
    let plugins = app.get_added_plugins::<AssetPlugin>();
    let (Some(assets), Some(folder)) = (plugins.first(), folder_of_the_game()) else {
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
                failed: HashSet::new(),
                reads: MessageCursor::default(),
                models: HashMap::new(),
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
    while end.recv_timeout(took.saturating_mul(PART).clamp(WAIT, LONGEST))
        == Err(RecvTimeoutError::Timeout)
    {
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

/// Returns a path in one form for all systems. Windows and macOS open `Tree.glb` for `tree.glb` too.
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn load_again(world: &mut World) {
    world.resource_scope(|world, mut follows: Mut<'_, Follows>| follows.load_again(world));
}

impl Follows {
    fn load_again(&mut self, world: &World) {
        let failed = world.resource::<Messages<AssetLoadFailedEvent<ScenePatch>>>();
        let failed = self.reads.read(failed).map(|event| event.path.clone());
        self.failed.extend(failed);
        let changed = self.changed.get_mut();
        let changed = changed.unwrap_or_else(PoisonError::into_inner);
        let changed: Vec<PathBuf> = changed
            .try_iter()
            .flatten()
            // What stands in `rock.png.meta` is about `rock.png`.
            .map(|path| match path.extension() {
                Some(kind) if kind == "meta" => path.with_extension(""),
                _ => path,
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        let server = world.resource::<AssetServer>();
        let keys: HashSet<String> = changed.iter().map(|path| key(path)).collect();
        let is_changed = |path: &AssetPath<'_>| {
            *path.source() == AssetSourceId::Default && keys.contains(&key(path.path()))
        };
        // What failed before can work now, such as a scene whose inner one had it inside again.
        let mut again: HashSet<AssetPath<'static>> = self.failed.drain().collect();
        again.extend(changed.into_iter().map(AssetPath::from));
        // Bevy notes which file is made of which others only while it watches.
        for (id, patch) in world.resource::<Assets<ScenePatch>>().iter() {
            let flat = patch.resolved.as_ref().and_then(|it| flat_of(&it.scene));
            if flat.is_some_and(|flat| flat.needs.iter().any(is_changed))
                && let Some(path) = server.get_path(id)
            {
                again.insert(path.into_owned());
            }
        }
        for path in files_in_use(world) {
            if !is_changed(&path) {
                continue;
            }
            if server.get_handle_untyped(&path).is_none() {
                // Only parts of the model are in use, and Bevy cannot load it again for one that is not in it any more.
                let whole = server.load_builder().load_untyped(path.clone());
                self.models.insert(path, whole);
            } else {
                again.insert(path);
            }
        }
        // Each is loaded by itself, so the order is no matter.
        let again: Vec<_> = again.into_iter().collect();
        for path in again {
            debug!("{path} changed");
            server.reload(path);
        }
    }
}

/// Returns the files of everything that Bevy can list, such as meshes, pictures and materials.
fn files_in_use(world: &World) -> Vec<AssetPath<'static>> {
    let server = world.resource::<AssetServer>();
    let registry = world.resource::<AppTypeRegistry>().read();
    let mut files = HashSet::new();
    for (_, assets) in registry.iter_with_data::<ReflectAsset>() {
        // A type can be known although its plugin is missing, and then nobody holds such files.
        let held = world.components().get_id(assets.assets_resource_type_id());
        if held.is_some_and(|held| world.contains_resource_by_id(held)) {
            let paths = assets.ids(world).filter_map(|id| server.get_path(id));
            files.extend(paths.map(|path| path.without_label().into_owned()));
        }
    }
    files.into_iter().collect()
}
