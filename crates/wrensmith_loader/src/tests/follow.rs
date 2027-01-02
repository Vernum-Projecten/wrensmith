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

/// Lets the game go on for so long that it sees every change and reads the files.
fn go_on(game: &mut Game) {
    for _ in 0..100 {
        game.app.update();
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn has_rooms(world: &World, thing: Entity, rooms: u32) -> bool {
    world
        .get::<House>(thing)
        .is_some_and(|house| house.rooms == rooms)
}

#[test]
fn a_changed_scene_shows_without_news_of_the_system() -> Answer {
    let home = tempfile::tempdir()?;
    // People give a folder such a name, and every system allows it.
    let folder = home.path().join("Zoë's big game {1} 島");
    fs::create_dir_all(&folder)?;
    let write = |name: &str, text: &str| fs::write(folder.join(name), text);
    write("one.bsn", &house(1))?;
    write("outer.bsn", ":\"one.bsn\" #Outer")?;
    write("waits.bsn", ":\"late.bsn\" #Waits")?;
    let mut game = game(&folder, follow::start);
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
    go_on(&mut game);
    // A scene that it is in goes on without it, as at a start.
    assert!(has_rooms(game.app.world(), one, 22));
    write("one.bsn", &house(5))?;
    game.until(|world| has_rooms(world, one, 5) && has_rooms(world, outer, 5))?;
    Ok(())
}

/// A model with these meshes, each with a material of its own.
fn rock(names: &[&str]) -> Result<String, &'static str> {
    let (before, after) = ROCK.split_once("\"meshes\": [").ok_or("the meshes")?;
    let (_, after) = after.split_once("\"skins\": [").ok_or("the skins")?;
    let (between, after) = after
        .split_once("\"materials\": [")
        .ok_or("the materials")?;
    let (_, after) = after.split_once("\"textures\": [").ok_or("the textures")?;
    let meshes: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(at, name)| {
            format!(
                "{{\"name\": \"{name}\", \"primitives\": [{{\"attributes\": {{\"POSITION\": 0}}, \"material\": {at}}}]}}"
            )
        })
        .collect();
    let materials: Vec<_> = names
        .iter()
        .map(|name| format!("{{\"name\": \"{name}\"}}"))
        .collect();
    let (meshes, materials) = (meshes.join(", "), materials.join(", "));
    Ok(format!(
        "{before}\"meshes\": [{meshes}], \"skins\": [{between}\"materials\": [{materials}], \"textures\": [{after}"
    ))
}

/// The game holds only parts of the model, and an export of Blender can leave out some of them.
#[test]
fn a_changed_model_is_loaded_again_also_without_some_of_its_parts() -> Answer {
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("rock.gltf");
    fs::write(&file, rock(&["Stone", "Moss"])?)?;
    let mut game = game(folder.path(), |app| {
        reads_models(app);
        follow::start(app);
    });
    let server = game.app.world().resource::<AssetServer>().clone();
    // The one that goes is the first that Bevy lists.
    let moss: Handle<Mesh> = server.load("rock.gltf#Mesh1/Primitive0");
    let stone: Handle<Mesh> = server.load("rock.gltf#Mesh0/Primitive0");
    let has = |world: &World, mesh: &Handle<Mesh>| world.resource::<Assets<Mesh>>().contains(mesh);
    game.until(|world| has(world, &moss) && has(world, &stone))?;
    let is_new = |world: &mut World, mesh: &Handle<Mesh>| {
        let mut told = world.resource_mut::<Messages<AssetEvent<Mesh>>>();
        told.drain().any(|event| event.is_modified(mesh))
    };
    for (text, mesh) in [
        (rock(&["Stone"])?, &stone),
        (rock(&["Another name"])?, &stone),
        (rock(&["Another name", "Moss", "More"])?, &moss),
    ] {
        fs::write(&file, text)?;
        game.until(|world| is_new(world, mesh))?;
        assert!(has(game.app.world(), &moss), "what the game shows stays");
    }
    // Half a file is no model, and the next one is.
    fs::write(&file, "{ \"asset\": ")?;
    go_on(&mut game);
    fs::write(&file, rock(&["Stone", "Moss"])?)?;
    game.until(|world| is_new(world, &stone))?;
    Ok(())
}

/// Somebody, or an AI tool, can save a file before it is right.
#[test]
fn a_mistake_in_an_inner_scene_leaves_what_the_game_shows() -> Answer {
    let folder = tempfile::tempdir()?;
    let write = |name: &str, text: &str| fs::write(folder.path().join(name), text);
    let enemy = |rooms: u32| scene(&format!("#Enemy HOUSE {{ rooms: {rooms} }} LAMP"));
    let level = |rooms: u32| {
        scene(&format!(
            "#Level HOUSE {{ rooms: {rooms} }} CHILDREN [ :\"enemy.bsn\" ]"
        ))
    };
    write("enemy.bsn", &enemy(1))?;
    write("level.bsn", &level(1))?;
    let mut game = game(folder.path(), follow::start);
    let top = game.spawn("level.bsn")?;
    let inside = game.named("Enemy");
    let by_game = game.app.world_mut().spawn(ChildOf(inside)).id();
    for mistake in ["#Enemy LAMP CHILDREN [ #A", ""] {
        write("enemy.bsn", mistake)?;
        write("level.bsn", &level(7))?;
        go_on(&mut game);
        assert!(has_rooms(game.app.world(), inside, 1), "{mistake}");
        // What waited comes with it.
        write("enemy.bsn", &enemy(1))?;
        game.until(|world| has_rooms(world, top, 7))?;
        assert!(game.app.world().get_entity(by_game).is_ok(), "{mistake}");
        write("level.bsn", &level(1))?;
        game.until(|world| has_rooms(world, top, 1))?;
    }
    write("enemy.bsn", &enemy(2))?;
    game.until(|world| has_rooms(world, inside, 2))?;
    Ok(())
}

/// The outer file did not change, and it is right again.
#[test]
fn a_circle_that_the_inner_scene_gives_up_shows() -> Answer {
    let folder = tempfile::tempdir()?;
    let write = |name: &str, text: &str| fs::write(folder.path().join(name), text);
    write("outer.bsn", &house(1))?;
    write("inner.bsn", ":\"outer.bsn\" #Inner")?;
    let mut game = game(folder.path(), follow::start);
    let outer = game.spawn("outer.bsn")?;
    write("outer.bsn", ":\"inner.bsn\" #Top")?;
    go_on(&mut game);
    assert!(has_rooms(game.app.world(), outer, 1));
    write("inner.bsn", &house(4))?;
    game.until(|world| has_rooms(world, outer, 4))?;
    Ok(())
}

/// `tree.bsn` opens `Tree.bsn` on Windows and macOS. Linux has no such file.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_name_in_other_letters_shows_too() -> Answer {
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("Tree.bsn");
    fs::write(&file, house(1))?;
    let mut game = game(folder.path(), follow::start);
    let tree = game.spawn("tree.bsn")?;
    fs::write(&file, house(8))?;
    game.until(|world| has_rooms(world, tree, 8))?;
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
