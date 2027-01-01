// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Other scenes that things start from, such as `:"tree.bsn"`.
//!
//! The loader of a game reads them, so a scene in a scene is here what it is in the game. Its first
//! thing is the thing that names it. The others are no things of the document, as with a model.

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};

use bevy::app::{App, SpawnScene, Update};
use bevy::asset::io::AssetSourceId;
use bevy::asset::{
    AssetApp as _, AssetEvent, AssetId, AssetLoadFailedEvent, AssetPath, AssetServer, Assets,
    Handle, UntypedAssetId,
};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::MessageCursor;
use bevy::ecs::message::Messages;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::schedule::common_conditions::on_message;
use bevy::ecs::system::Local;
use bevy::ecs::world::{FromWorld as _, World};
use bevy::scene::ScenePatch;
use wrensmith_bsn::PartKind;
use wrensmith_loader::host::{Inside, LoadedScene, Size, check_depth};
use wrensmith_loader::{BsnLoader, TooLarge, values};
use wrensmith_scene::{Document, ThingId, ThingView};

use super::ShownScene;
use super::build::stays_out;
use crate::scene::Files;
use crate::scene::copy::{self, make_again};
use crate::scene::source::Loader;

/// Another scene that a thing starts from.
#[derive(Debug)]
pub(super) struct Base {
    pub(super) file: Handle<ScenePatch>,
    path: AssetPath<'static>,
    /// Nothing while it is read, and when it cannot be used.
    pub(super) scene: Option<LoadedScene>,
    pub(super) inside: Inside,
}

/// The other scenes whose files changed while the view has them.
#[derive(Debug, Default)]
pub(super) struct ChangedBases {
    /// Those that are read now.
    reading: HashSet<UntypedAssetId>,
    /// Whether one was read again since the scene is in the view.
    is_any: bool,
    /// Whether what was told about the scene can be right now.
    is_due: bool,
}

/// The most things and components that other scenes bring into the view, as many as a scene may have.
pub(super) const MOST: usize = if cfg!(test) { 10_000 } else { 1_000_000 };

pub(super) fn add_to(app: &mut App) {
    let loader = BsnLoader::from_world(app.world_mut())
        .keep_unknown_lists()
        .stay_in_the_source();
    app.add_systems(Update, read_again);
    app.register_asset_loader(loader).add_systems(
        SpawnScene,
        (
            follow_files.run_if(on_message::<AssetEvent<ScenePatch>>),
            tell_again,
        )
            .chain()
            .after(bevy::app::SceneSpawnerSystems::SceneSpawn),
    );
}

/// Reads the other scenes again whose files changed, also when the file is one further inside.
fn read_again(
    files: Res<Files>,
    server: Res<AssetServer>,
    patches: Res<Assets<ScenePatch>>,
    mut shown: ResMut<ShownScene>,
) {
    let changed = files.take_changed();
    if changed.is_empty() {
        return;
    }
    let needs_it = |base: &&Base| {
        let scene = patches.get(&base.file).and_then(LoadedScene::of);
        // Nobody knows what one needs that cannot be read, or that is read now.
        server.load_state(&base.file).is_failed()
            || shown.changed.reading.contains(&base.file.id().untyped())
            || scene.is_none_or(|scene| {
                scene
                    .files()
                    .any(|file| changed.iter().any(|path| path == file))
            })
    };
    let bases = shown.bases.values().filter(needs_it);
    let bases: BTreeMap<UntypedAssetId, AssetPath<'static>> = bases
        .map(|base| (base.file.id().untyped(), base.path.clone()))
        .collect();
    for (file, path) in bases {
        shown.changed.reading.insert(file);
        shown.changed.is_any = true;
        server.reload(path);
    }
}

/// Makes the things again whose other scene was read now.
fn follow_files(world: &mut World, mut seen: Local<MessageCursor<AssetEvent<ScenePatch>>>) {
    let events = world.resource::<Messages<AssetEvent<ScenePatch>>>();
    let events = seen.read(events).filter_map(|event| match event {
        AssetEvent::LoadedWithDependencies { id } => Some(*id),
        _ => None,
    });
    let read: HashSet<AssetId<ScenePatch>> = events.collect();
    let mut shown = world.resource_mut::<ShownScene>();
    let reading = &mut shown.changed.reading;
    reading.retain(|file| !read.iter().any(|read| read.untyped() == *file));
    shown.changed.is_due |= shown.changed.is_any;
    let bases = &shown.bases;
    let things = bases
        .iter()
        .filter(|(_, base)| read.contains(&base.file.id()));
    let mut things: Vec<ThingId> = things.map(|(thing, _)| *thing).collect();
    if !things.is_empty() {
        things.sort_unstable();
        make_again(world, &things);
    }
}

/// Tells anew what is not in the view, as soon as every scene that changed was read.
fn tell_again(world: &mut World, mut seen: Local<MessageCursor<AssetLoadFailedEvent<ScenePatch>>>) {
    let failures = world.resource::<Messages<AssetLoadFailedEvent<ScenePatch>>>();
    let failed: Vec<UntypedAssetId> = seen.read(failures).map(|it| it.id.untyped()).collect();
    let now = world.resource::<ShownScene>();
    if !now.changed.is_due && failed.is_empty() {
        return;
    }
    let mut shown = world.resource_mut::<ShownScene>();
    let ShownScene { bases, changed, .. } = &mut *shown;
    let used: HashSet<UntypedAssetId> = bases
        .values()
        .map(|base| base.file.id().untyped())
        .collect();
    changed
        .reading
        .retain(|file| used.contains(file) && !failed.contains(file));
    if changed.is_due && changed.reading.is_empty() {
        changed.is_due = false;
        copy::tell_again(world);
    }
}

/// Returns the other scene that a thing starts from. Only the first one that a game takes counts.
fn path_of(view: &ThingView<'_>, files: &values::Files) -> Option<AssetPath<'static>> {
    let mut paths = view.parts().filter_map(|part| match part.read()?.kind {
        PartKind::Scene { file, .. } => files.scene(&file, &AssetSourceId::Default).ok(),
        _ => None,
    });
    paths.next()
}

impl ShownScene {
    /// Returns the other scene that a thing starts from, when it was read.
    pub(super) fn scene_of(&self, thing: ThingId) -> Option<&LoadedScene> {
        self.bases.get(&thing)?.scene.as_ref()
    }

    /// Whether a thing starts from another scene than before.
    pub(super) fn has_other_base(&self, view: &ThingView<'_>, files: &values::Files) -> bool {
        let known = self.bases.get(&view.id()).map(|base| &base.path);
        known != path_of(view, files).as_ref()
    }

    /// Finds the things whose other scene is too deep now and was not before, or the other way round.
    pub(super) fn with_other_depth(&self, world: &World, document: &Document) -> Vec<ThingId> {
        let patches = world.resource::<Assets<ScenePatch>>();
        let bases = self.bases.iter().filter(|(thing, base)| {
            let scene = patches.get(&base.file).and_then(LoadedScene::of);
            let Some((view, scene)) = document.thing(**thing).zip(scene) else {
                return false;
            };
            check_both(depth_of(document, &view), scene.depth()).is_ok() != base.scene.is_some()
        });
        let mut things: Vec<ThingId> = bases.map(|(thing, _)| *thing).collect();
        things.sort_unstable();
        things
    }

    /// Gives a thing everything that is in the scene that it starts from. Returns the limit when that is
    /// too much.
    pub(super) fn bring_base(
        &mut self,
        world: &mut World,
        document: &Document,
        view: &ThingView<'_>,
    ) -> Result<(), TooLarge> {
        // The file stays loaded while it is taken anew.
        let old = self.remove_base(world, view.id());
        let files = Loader::of(world).now();
        let path = path_of(view, &files);
        let entity = self.things.get(&view.id());
        // A system of a game can have removed it.
        let entity = entity.filter(|entity| world.get_entity(**entity).is_ok());
        let (Some(path), Some(entity)) = (path, entity) else {
            return Ok(());
        };
        let file = files
            .load(TypeId::of::<ScenePatch>(), path.clone())
            .typed::<ScenePatch>();
        self.add_files(HashSet::from([file.id().untyped()]));
        drop(old);
        let patches = world.resource::<Assets<ScenePatch>>();
        let mut scene = patches.get(&file).and_then(LoadedScene::of);
        let size = scene.as_ref().map_or(Size::default(), LoadedScene::size);
        let depth = scene.as_ref().map_or(0, LoadedScene::depth);
        let fits = check(
            self.size_of_bases.with(size),
            depth_of(document, view),
            depth,
        );
        if fits.is_err() {
            scene = None;
        }
        let mut inside = Inside::default();
        if let Some(scene) = &scene {
            self.size_of_bases = self.size_of_bases.with(size);
            inside = scene.spawn_inside(world, *entity, &stays_out());
            // They stand before the things of the document, as in the game.
            let first: Vec<Entity> = children(world, *entity, &inside).collect();
            world.entity_mut(*entity).insert_children(0, &first);
        }
        let base = Base {
            file,
            path,
            scene,
            inside,
        };
        self.bases.insert(view.id(), base);
        fits
    }

    /// Returns the limit that keeps the other scene of a thing out of the view.
    pub(super) fn limit_of(
        &self,
        world: &World,
        document: &Document,
        view: &ThingView<'_>,
    ) -> Option<TooLarge> {
        let base = self
            .bases
            .get(&view.id())
            .filter(|base| base.scene.is_none())?;
        let patches = world.resource::<Assets<ScenePatch>>();
        let scene = patches.get(&base.file).and_then(LoadedScene::of)?;
        let size = self.size_of_bases.with(scene.size());
        check(size, depth_of(document, view), scene.depth()).err()
    }

    /// Removes what another scene brought into a thing.
    pub(super) fn remove_base(&mut self, world: &mut World, thing: ThingId) -> Option<Base> {
        let base = self.bases.remove(&thing)?;
        let size = base.scene.as_ref();
        let size = size.map_or(Size::default(), LoadedScene::size);
        self.size_of_bases = self.size_of_bases.without(size);
        for inside in base.inside.iter() {
            // Most went with the thing that they are in.
            if let Ok(inside) = world.get_entity_mut(inside) {
                inside.despawn();
            }
        }
        Some(base)
    }

    /// Returns what another scene put directly into a thing.
    pub(super) fn children_of_base<'a>(
        &'a self,
        world: &'a World,
        thing: ThingId,
    ) -> impl Iterator<Item = Entity> + 'a {
        let parent = self.things.get(&thing).copied();
        let base = self.bases.get(&thing);
        let both = parent.zip(base).into_iter();
        both.flat_map(|(parent, base)| children(world, parent, &base.inside))
    }
}

/// Refuses what the loader of a game refuses.
fn check(size: Size, outside: usize, inside: usize) -> Result<(), TooLarge> {
    size.check()?;
    if size.parts > MOST {
        return Err(TooLarge::Parts(MOST));
    }
    check_both(outside, inside)
}

/// Refuses what stands too deep with another scene. A thing and the top of that are one.
fn check_both(outside: usize, inside: usize) -> Result<(), TooLarge> {
    check_depth(outside.saturating_add(inside).saturating_sub(1))
}

/// Counts the things that this one is in, with itself.
fn depth_of(document: &Document, thing: &ThingView<'_>) -> usize {
    let mut depth = 1_usize;
    let mut owner = thing.owner();
    while let Some((id, _)) = owner {
        depth = depth.saturating_add(1);
        owner = document.thing(id).and_then(|thing| thing.owner());
    }
    depth
}

fn children<'a>(
    world: &'a World,
    parent: Entity,
    inside: &'a Inside,
) -> impl Iterator<Item = Entity> + 'a {
    let is_child = move |thing: &Entity| {
        let of = world.get::<ChildOf>(*thing);
        of.is_some_and(|of| of.parent() == parent)
    };
    inside.iter().filter(is_child)
}
