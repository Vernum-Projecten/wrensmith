// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The loader of Bevy for a scene file.

use std::any::TypeId;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io;
use std::sync::{Arc, Weak};

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, AssetPath, AssetServer, LoadContext, ReflectAsset, ReflectHandle};
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::{FromWorld, World};
use bevy::reflect::TypePath;
use bevy::scene::ScenePatch;
use tracing::{error, info};
use wrensmith_bsn::Mistake;

use crate::build::FileScene;
use crate::compile::{Base, Source};
use crate::flat::Flat;
use crate::left_out::{LeftOut, Notes, Why};
use crate::size::TooLarge;
use crate::values::Files;

/// Files stand at most so deep inside each other.
const DEEPEST: usize = 64;

/// The asset server, for those that it holds itself, such as a loader. With the server in them, both would stay when
/// their `App` goes.
#[derive(Resource)]
struct Server(Arc<AssetServer>);

/// Returns the asset server for something that the server holds. It is gone when its `App` is.
pub fn server_of(world: &mut World) -> Weak<AssetServer> {
    if world.get_resource::<Server>().is_none() {
        let server = world.resource::<AssetServer>().clone();
        world.insert_resource(Server(Arc::new(server)));
    }
    Arc::downgrade(&world.resource::<Server>().0)
}

/// Loads a `.bsn` file as a [`ScenePatch`].
#[derive(TypePath)]
pub struct BsnLoader {
    registry: AppTypeRegistry,
    server: Weak<AssetServer>,
    keeps_unknown_lists: bool,
    stays_in_the_source: bool,
}

impl BsnLoader {
    /// Also makes the things in a list whose type is unknown, and lets them belong to nothing.
    ///
    /// An editor does not have the types of the game, and shows as much as it can.
    #[doc(hidden)]
    #[must_use]
    pub const fn keep_unknown_lists(mut self) -> Self {
        self.keeps_unknown_lists = true;
        self
    }

    /// Takes a path without a source as one in the source of its scene.
    ///
    /// In a game it is one of the usual files, as everywhere in Bevy. An editor gives each project a source of
    /// its own.
    #[doc(hidden)]
    #[must_use]
    pub const fn stay_in_the_source(mut self) -> Self {
        self.stays_in_the_source = true;
        self
    }

    fn files_of(&self, scene: &AssetPath<'static>) -> Result<Files, BsnLoaderError> {
        let server = self.server()?;
        Ok(if self.stays_in_the_source {
            Files::in_source(server, scene.source().clone_owned())
        } else {
            Files::new(server)
        })
    }

    fn server(&self) -> Result<AssetServer, BsnLoaderError> {
        let server = self.server.upgrade().ok_or(BsnLoaderError::Over)?;
        Ok((*server).clone())
    }
}

impl fmt::Debug for BsnLoader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BsnLoader").finish_non_exhaustive()
    }
}

impl FromWorld for BsnLoader {
    fn from_world(world: &mut World) -> Self {
        Self {
            registry: world.resource::<AppTypeRegistry>().clone(),
            server: server_of(world),
            keeps_unknown_lists: false,
            stays_in_the_source: false,
        }
    }
}

/// Why a file is no scene.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BsnLoaderError {
    /// The system does not give the file.
    #[error("the scene cannot be read")]
    Io(#[from] io::Error),
    /// It is no text.
    #[error("the scene is not text in UTF-8")]
    NotUtf8(#[from] std::str::Utf8Error),
    /// The text has a mistake.
    #[error("the scene has a mistake in {0}")]
    Mistake(#[from] Mistake),
    /// Scenes include each other without end.
    #[error("the scene {0} is inside itself")]
    Circle(AssetPath<'static>),
    /// So many scenes stand inside each other that it is no use to go on.
    #[error("more than {0} scenes stand inside each other")]
    TooDeep(usize),
    /// With the scenes in it, it is more than a program can hold.
    #[error(transparent)]
    TooLarge(#[from] TooLarge),
    /// The `App` is gone.
    #[error("the program ended")]
    Over,
}

impl AssetLoader for BsnLoader {
    type Asset = ScenePatch;
    type Settings = ();
    type Error = BsnLoaderError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        (): &(),
        context: &mut LoadContext<'_>,
    ) -> Result<ScenePatch, BsnLoaderError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let path = context.path().clone_owned();
        let sources = self.read_all(&path, bytes, context).await?;
        let no_loader = self.kinds_without_loader().await?;
        let flat = {
            let registry = self.registry.read();
            Flat::of(&path, &sources, &registry, self.files_of(&path)?, no_loader)?
        };
        tell(&path, &flat.left_out);
        Ok(ScenePatch {
            scene: Some(Box::new(FileScene(Arc::new(flat)))),
            // A picture that is missing would keep the whole scene away.
            dependencies: Vec::new(),
            resolved: None,
        })
    }

    fn extensions(&self) -> &[&str] {
        &["bsn"]
    }
}

/// Writes to the log what is left out.
///
/// The server of a game can be built without the parts of Bevy that draw, and uses the same scenes.
/// So a part of Bevy that is not there is no mistake.
fn tell(path: &AssetPath<'_>, left_out: &Notes) {
    let notes = left_out.list.iter();
    let (of_bevy, others): (Vec<_>, Vec<_>) = notes.partition(|it| it.is_part_of_bevy());
    for left_out in others {
        error!("{left_out}");
    }
    if left_out.more > 0 {
        error!(
            "{path}: {} more parts or values are left out",
            left_out.more
        );
    }
    let names: BTreeSet<&str> = of_bevy.iter().map(|it| &*it.what).collect();
    if !names.is_empty() {
        info!("{path}: this program runs without {names:?}, so they are left out");
    }
}

/// The scenes that a scene needs, and itself.
pub(crate) type Sources = HashMap<AssetPath<'static>, Source>;

impl BsnLoader {
    /// Reads a scene and every scene in it. One that cannot be read is left out.
    ///
    /// Bevy notes each file that is read here, and loads the scene again when one changes.
    async fn read_all(
        &self,
        path: &AssetPath<'static>,
        bytes: Vec<u8>,
        context: &mut LoadContext<'_>,
    ) -> Result<Sources, BsnLoaderError> {
        let first = self.read(path, &bytes)?;
        let mut size = first.size();
        let mut waiting = first.uses(path);
        let mut sources = Sources::from([(path.clone(), first)]);
        while let Some((file, Base { path: base, line })) = waiting.pop() {
            if sources.contains_key(&base) {
                continue;
            }
            let files = self.files_of(&base)?;
            let read = self.read_other(&base, context).await;
            let source = read.unwrap_or_else(|(problem, is_missing)| {
                let left_out = LeftOut {
                    file,
                    line,
                    what: files.as_written(&base).to_string(),
                    why: Why::Scene(problem),
                    times: 1,
                };
                let mut notes = Notes::default();
                notes.add(left_out);
                Source {
                    left_out: notes,
                    is_missing,
                    ..Source::default()
                }
            });
            size = size.with(source.size());
            size.check()?;
            waiting.extend(source.uses(&base));
            sources.insert(base, source);
        }
        check_circles(path, &sources)?;
        Ok(sources)
    }

    /// Finds the kinds of files that nothing in this program loads. Bevy ends a program that asks for one.
    async fn kinds_without_loader(&self) -> Result<HashSet<TypeId>, BsnLoaderError> {
        let server = self.server()?;
        let asked: BTreeSet<TypeId> = {
            let registry = self.registry.read();
            let handles = registry.iter_with_data::<ReflectHandle>();
            let kinds = handles.map(|(_, handle)| handle.asset_type_id());
            // A plugin that brings files of its own says so here, with or without a loader.
            let is_there = |kind| registry.get_type_data::<ReflectAsset>(kind).is_some();
            kinds.filter(|kind| !is_there(*kind)).collect()
        };
        let mut missing = HashSet::new();
        for kind in asked {
            let loader = server.get_asset_loader_with_asset_type_id(kind);
            if loader.await.is_err() {
                missing.insert(kind);
            }
        }
        Ok(missing)
    }

    /// Reads a scene in a scene. A problem comes with whether the file itself did not come.
    async fn read_other(
        &self,
        base: &AssetPath<'static>,
        context: &mut LoadContext<'_>,
    ) -> Result<Source, (String, bool)> {
        let bytes = context.read_asset_bytes(base.clone()).await;
        let bytes = bytes.map_err(|error| (error.to_string(), true))?;
        let source = self.read(base, &bytes);
        source.map_err(|error| (error.to_string(), false))
    }

    fn read(&self, path: &AssetPath<'static>, bytes: &[u8]) -> Result<Source, BsnLoaderError> {
        let text = str::from_utf8(bytes)?;
        let registry = self.registry.read();
        Ok(Source::read(
            path,
            text,
            &registry,
            &self.files_of(path)?,
            self.keeps_unknown_lists,
        )?)
    }
}

/// Refuses scenes that include each other in a circle, or that stand too deep.
fn check_circles(first: &AssetPath<'static>, sources: &Sources) -> Result<(), BsnLoaderError> {
    let mut done: HashSet<&AssetPath<'static>> = HashSet::new();
    // The scenes from the first one to the one that is looked at, with what is left of each.
    let mut around = vec![(first, bases(first, sources))];
    while let Some((path, left)) = around.last_mut() {
        let Some(base) = left.pop() else {
            done.insert(path);
            around.pop();
            continue;
        };
        if done.contains(base) {
            continue;
        }
        if around.iter().any(|(path, _)| *path == base) {
            return Err(BsnLoaderError::Circle(base.clone()));
        }
        if around.len() >= DEEPEST {
            return Err(BsnLoaderError::TooDeep(DEEPEST));
        }
        around.push((base, bases(base, sources)));
    }
    Ok(())
}

fn bases<'s>(path: &AssetPath<'static>, sources: &'s Sources) -> Vec<&'s AssetPath<'static>> {
    let source = sources.get(path);
    source.into_iter().flat_map(Source::bases).collect()
}
