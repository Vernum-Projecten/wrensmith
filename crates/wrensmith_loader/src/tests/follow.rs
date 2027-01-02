// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changed files in a game where Bevy does not watch them, so no news of the system comes either.

use std::fs;
use std::path::Path;

use bevy::asset::AssetEvent;
use bevy::ecs::message::Messages;
use bevy::mesh::Mesh;

use super::models::reads_models;
use super::*;
use crate::build::FileThing;
use crate::follow;

const ROCK: &str = include_str!("rock.gltf");

fn game(folder: &Path, more: impl FnOnce(&mut App)) -> Game {
    let assets = AssetPlugin {
        file_path: folder.to_string_lossy().into_owned(),
        watch_for_changes_override: Some(false),
        ..AssetPlugin::default()
    };
    let app = Game::start(App::new(), assets, more);
    Game { app, files: None }
}

fn house(rooms: u32) -> String {
    scene(&format!("#Top HOUSE {{ rooms: {rooms} }}"))
}

fn has_rooms(world: &World, thing: Entity, rooms: u32) -> bool {
    world
        .get::<House>(thing)
        .is_some_and(|house| house.rooms == rooms)
}

#[test]
fn a_changed_scene_shows_without_news_of_the_system() -> Answer {
    let folder = tempfile::tempdir()?;
    let write = |name: &str, text: &str| fs::write(folder.path().join(name), text);
    write("one.bsn", &house(1))?;
    write("outer.bsn", ":\"one.bsn\" #Outer")?;
    write("waits.bsn", ":\"late.bsn\" #Waits")?;
    let mut game = game(folder.path(), follow::start);
    let (one, outer) = (game.spawn("one.bsn")?, game.spawn("outer.bsn")?);
    let waits = game.spawn("waits.bsn")?;
    write("one.bsn", &house(22))?;
    game.until(|world| has_rooms(world, one, 22) && has_rooms(world, outer, 22))?;
    write("late.bsn", &house(3))?;
    game.until(|world| has_rooms(world, waits, 3))?;
    // The reader refuses this one, as one that another program did not finish.
    write("one.bsn", "#Top wrensmith_loader::tests::House { rooms: ")?;
    write("late.bsn", &house(444))?;
    game.until(|world| has_rooms(world, waits, 444))?;
    (0..20).for_each(|_| game.app.update());
    // A scene that it is in goes on without it, as at a start.
    assert!(has_rooms(game.app.world(), one, 22));
    write("one.bsn", &house(5))?;
    game.until(|world| has_rooms(world, one, 5) && has_rooms(world, outer, 5))?;
    Ok(())
}

/// The game holds only a part of the model, and Bevy forgets then that the file is in use.
#[test]
fn a_changed_model_is_loaded_again() -> Answer {
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("rock.gltf");
    fs::write(&file, ROCK)?;
    let mut game = game(folder.path(), |app| {
        reads_models(app);
        follow::start(app);
    });
    let server = game.app.world().resource::<AssetServer>().clone();
    let shape: Handle<Mesh> = server.load("rock.gltf#Mesh0/Primitive0");
    game.until(|world| world.resource::<Assets<Mesh>>().contains(&shape))?;
    fs::write(&file, format!("{ROCK}\n"))?;
    game.until(|world| {
        let mut told = world.resource_mut::<Messages<AssetEvent<Mesh>>>();
        told.drain().any(|event| event.is_modified(&shape))
    })?;
    Ok(())
}

/// A game that is finished does no work for this.
#[test]
fn without_the_variable_nothing_is_noted() -> Answer {
    let folder = tempfile::tempdir()?;
    fs::write(folder.path().join("one.bsn"), house(1))?;
    for follows in [false, true] {
        let start = if follows {
            follow::start
        } else {
            |_: &mut App| {}
        };
        let mut game = game(folder.path(), start);
        let _: Entity = game.spawn("one.bsn")?;
        let world = game.app.world_mut();
        assert_eq!(follow::follows(world), follows);
        let noted = world.query::<&FileThing>().iter(world).count();
        assert_eq!(noted, usize::from(follows));
    }
    Ok(())
}
