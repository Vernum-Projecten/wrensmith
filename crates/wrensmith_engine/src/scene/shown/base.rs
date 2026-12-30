// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Other scenes that things start from, such as `:"tree.bsn"`.
//!
//! The loader of a game reads them, so a scene in a scene is here what it is in the game. Its first
//! thing is the thing that names it. The others are no things of the document, as with a model.

use std::collections::HashSet;

use bevy::app::{App, SpawnScene};
use bevy::asset::{AssetApp as _, AssetEvent, AssetId, AssetPath, AssetServer, Assets, Handle};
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
use wrensmith_loader::BsnLoader;
use wrensmith_loader::host::{Inside, LoadedScene};
use wrensmith_scene::{ThingId, ThingView};

use super::ShownScene;
use crate::scene::open::show_again;

/// Another scene that a thing starts from.
#[derive(Debug)]
pub(super) struct Base {
    pub(super) file: Handle<ScenePatch>,
    path: AssetPath<'static>,
    /// Nothing while it is read, and when it cannot be used.
    pub(super) scene: Option<LoadedScene>,
    pub(super) inside: Inside,
}

/// The most things and components that other scenes bring into the view, as many as a scene may have.
pub(super) const MOST: usize = if cfg!(test) { 10_000 } else { 1_000_000 };

pub(super) fn add_to(app: &mut App) {
    let loader = BsnLoader::from_world(app.world_mut()).keep_unknown_lists();
    app.register_asset_loader(loader).add_systems(
        SpawnScene,
        follow_files
            .run_if(on_message::<AssetEvent<ScenePatch>>)
            .after(bevy::app::SceneSpawnerSystems::SceneSpawn),
    );
}

/// Makes the things again whose other scene was read now.
fn follow_files(world: &mut World, mut seen: Local<MessageCursor<AssetEvent<ScenePatch>>>) {
    let events = world.resource::<Messages<AssetEvent<ScenePatch>>>();
    let events = seen.read(events).filter_map(|event| match event {
        AssetEvent::LoadedWithDependencies { id } => Some(*id),
        _ => None,
    });
    let read: HashSet<AssetId<ScenePatch>> = events.collect();
    let bases = &world.resource::<ShownScene>().bases;
    let things = bases
        .iter()
        .filter(|(_, base)| read.contains(&base.file.id()));
    let mut things: Vec<ThingId> = things.map(|(thing, _)| *thing).collect();
    if !things.is_empty() {
        things.sort_unstable();
        show_again(world, &things);
    }
}

/// Returns the other scene that a thing starts from. Only the first one counts.
pub(super) fn path_of(view: &ThingView<'_>) -> Option<AssetPath<'static>> {
    let mut files = view.parts().filter_map(|part| match part.read()?.kind {
        PartKind::Scene { file, .. } => Some(file.into_owned()),
        _ => None,
    });
    let path = AssetPath::try_parse(&files.next()?).ok()?.into_owned();
    Some(path)
}

impl ShownScene {
    /// Returns the other scene that a thing starts from, when it was read.
    pub(super) fn scene_of(&self, thing: ThingId) -> Option<&LoadedScene> {
        self.bases.get(&thing)?.scene.as_ref()
    }

    /// Whether a thing starts from another scene than before.
    pub(super) fn has_other_base(&self, view: &ThingView<'_>) -> bool {
        let known = self.bases.get(&view.id()).map(|base| &base.path);
        known != path_of(view).as_ref()
    }

    /// Gives a thing everything that is in the scene that it starts from. Returns false when the
    /// view has too many things for that.
    pub(super) fn bring_base(&mut self, world: &mut World, view: &ThingView<'_>) -> bool {
        // The file stays loaded while it is taken anew.
        let old = self.remove_base(world, view.id());
        let (Some(path), Some(entity)) = (path_of(view), self.things.get(&view.id())) else {
            return true;
        };
        let file: Handle<ScenePatch> = world.resource::<AssetServer>().load(path.clone());
        self.add_files(HashSet::from([file.id().untyped()]));
        drop(old);
        let patches = world.resource::<Assets<ScenePatch>>();
        let mut scene = patches.get(&file).and_then(LoadedScene::of);
        let size = scene.as_ref().map_or(0, LoadedScene::size);
        let fits = self.size_of_bases.saturating_add(size) <= MOST;
        if !fits {
            scene = None;
        }
        let mut inside = Inside::default();
        if let Some(scene) = &scene {
            self.size_of_bases = self.size_of_bases.saturating_add(size);
            inside = scene.spawn_inside(world, *entity);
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

    /// Removes what another scene brought into a thing.
    pub(super) fn remove_base(&mut self, world: &mut World, thing: ThingId) -> Option<Base> {
        let base = self.bases.remove(&thing)?;
        let size = base.scene.as_ref().map_or(0, LoadedScene::size);
        self.size_of_bases = self.size_of_bases.saturating_sub(size);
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
