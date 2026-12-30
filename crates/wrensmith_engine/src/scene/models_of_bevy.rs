// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every model of the examples of Bevy, which the engine has to show and then rest.

use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::asset::{AssetServer, Assets, LoadState, RecursiveDependencyLoadState};
use bevy::camera::Camera3d;
use bevy::ecs::entity::Entity;
use bevy::gltf::Gltf;
use bevy::transform::components::Transform;
use bevy::world_serialization::WorldAssetRoot;
use wrensmith_project::ProjectRoot;

use super::Files;
use crate::pace::tests::{engine, round};

/// The folder with the sources of the Bevy that we use, which hold its `assets`.
const SOURCES: &str = "BEVY_SOURCES";

/// So many rounds without a drawing are rest.
const REST: u32 = 100;

/// A model that is not at rest after this time never is. Each one takes less than a second here.
const LONGEST: Duration = Duration::from_secs(60);

/// Shows every scene of a model until nothing is read or drawn any more, and takes them away.
fn show(app: &mut App, model: &Path) -> Result<(), String> {
    let mut shown = None;
    let result = wait_for_rest(app, model, &mut shown);
    for scene in shown.into_iter().flatten() {
        app.world_mut().despawn(scene);
    }
    result
}

fn wait_for_rest(
    app: &mut App,
    model: &Path,
    shown: &mut Option<Vec<Entity>>,
) -> Result<(), String> {
    let server = app.world().resource::<AssetServer>().clone();
    let files = app.world().resource::<Files>().clone();
    let model = server.load::<Gltf>(model.to_owned());
    let (start, mut quiet) = (Instant::now(), 0);
    while quiet < REST {
        if start.elapsed() > LONGEST {
            return Err("it never rests".to_owned());
        }
        if let LoadState::Failed(error) = server.load_state(&model) {
            return Err(error.to_string());
        }
        // Bevy never calls a model whole when it has a picture for a feature that is off. So only
        // a failure counts here.
        let whole = server.recursive_dependency_load_state(&model);
        if let RecursiveDependencyLoadState::Failed(error) = whole {
            return Err(error.to_string());
        }
        let world = app.world_mut();
        if shown.is_none()
            && let Some(model) = world.resource::<Assets<Gltf>>().get(&model)
        {
            let scenes = model.scenes.clone().into_iter();
            let scenes = scenes.map(|scene| (WorldAssetRoot(scene), Transform::default()));
            *shown = Some(scenes.map(|scene| world.spawn(scene).id()).collect());
        }
        let is_busy = round(app) || shown.is_none() || files.loading().is_reading();
        quiet = if is_busy { 0 } else { quiet + 1 };
        thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

fn find_models(folder: &Path, models: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            find_models(&path, models)?;
        } else if path
            .extension()
            .is_some_and(|kind| kind == "gltf" || kind == "glb")
        {
            models.push(path);
        }
    }
    Ok(())
}

#[test]
#[ignore = "it needs the sources of Bevy, so it runs at night"]
fn every_model_of_bevy_shows_and_rests() -> Result<(), Box<dyn Error>> {
    let sources = env::var_os(SOURCES).ok_or("no folder with the sources of Bevy")?;
    let sources = PathBuf::from(sources);
    let assets = sources.join("assets");
    let mut models = Vec::new();
    find_models(&assets, &mut models)?;
    models.sort();
    assert!(models.len() >= 28, "{models:?}");
    let mut app = engine();
    let files = app.world().resource::<Files>();
    files.open(ProjectRoot::open(&sources)?);
    let camera = (Camera3d::default(), Transform::from_xyz(0.0, 1.0, 9.0));
    app.world_mut().spawn(camera);
    let mut wrong = Vec::new();
    for model in &models {
        let model = model.strip_prefix(&assets)?;
        if let Err(problem) = show(&mut app, model) {
            wrong.push(format!("{}: {problem}", model.display()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    Ok(())
}
