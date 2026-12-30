// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The loader of Bevy for a scene file.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io;
use std::sync::Arc;

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, AssetPath, AssetServer, LoadContext};
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::world::{FromWorld, World};
use bevy::reflect::TypePath;
use bevy::scene::ScenePatch;
use tracing::error;
use wrensmith_bsn::Mistake;

use crate::build::FileScene;
use crate::compile::{Base, Source};
use crate::flat::{Flat, TooLarge};
use crate::left_out::{LeftOut, Why};

/// Files stand at most so deep inside each other.
const DEEPEST: usize = 64;

/// Loads a `.bsn` file as a [`ScenePatch`].
#[derive(TypePath)]
pub struct BsnLoader {
    registry: AppTypeRegistry,
    server: AssetServer,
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
            server: world.resource::<AssetServer>().clone(),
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
    /// With the scenes in it, it has more things than a scene may have.
    #[error(transparent)]
    TooLarge(#[from] TooLarge),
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
        let flat = {
            let registry = self.registry.read();
            Flat::of(&path, &sources, &registry, &self.server)?
        };
        for left_out in &flat.left_out {
            error!("{left_out}");
        }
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
        let mut parts = first.size();
        let mut waiting = first.uses(path);
        let mut sources = Sources::from([(path.clone(), first)]);
        while let Some((file, Base { path: base, line })) = waiting.pop() {
            if sources.contains_key(&base) {
                continue;
            }
            let read = self.read_other(&base, context).await;
            let source = read.unwrap_or_else(|problem| {
                let left_out = LeftOut {
                    file,
                    line,
                    what: base.to_string(),
                    why: Why::Scene(problem),
                };
                Source {
                    left_out: vec![left_out],
                    ..Source::default()
                }
            });
            parts = parts.saturating_add(source.size());
            TooLarge::check(parts)?;
            waiting.extend(source.uses(&base));
            sources.insert(base, source);
        }
        check_circles(path, &sources)?;
        Ok(sources)
    }

    async fn read_other(
        &self,
        base: &AssetPath<'static>,
        context: &mut LoadContext<'_>,
    ) -> Result<Source, String> {
        let bytes = context.read_asset_bytes(base.clone()).await;
        let bytes = bytes.map_err(|error| error.to_string())?;
        let source = self.read(base, &bytes);
        source.map_err(|error| error.to_string())
    }

    fn read(&self, path: &AssetPath<'static>, bytes: &[u8]) -> Result<Source, BsnLoaderError> {
        let text = str::from_utf8(bytes)?;
        let registry = self.registry.read();
        Ok(Source::read(path, text, &registry)?)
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
        if around.len() >= DEEPEST || around.iter().any(|(path, _)| *path == base) {
            return Err(BsnLoaderError::Circle(base.clone()));
        }
        around.push((base, bases(base, sources)));
    }
    Ok(())
}

fn bases<'s>(path: &AssetPath<'static>, sources: &'s Sources) -> Vec<&'s AssetPath<'static>> {
    let source = sources.get(path);
    source.into_iter().flat_map(Source::bases).collect()
}
