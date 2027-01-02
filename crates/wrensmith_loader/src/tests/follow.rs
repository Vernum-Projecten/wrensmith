// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::Path;
use std::time::Instant;

use bevy::app::{App, TaskPoolPlugin};
use bevy::asset::{AssetPlugin, AssetServer, Assets, Handle};
use bevy::gltf::GltfPlugin;
use bevy::image::ImagePlugin;
use bevy::mesh::{Mesh, MeshPlugin};
use bevy::scene::ScenePlugin;
use bevy::transform::TransformPlugin;
use bevy::world_serialization::WorldSerializationPlugin;

use super::{Answer, Game, House, Told, scene};
use crate::BsnPlugin;

/// Bevy does not watch here, as in a game without its feature.
fn game(folder: &Path) -> Game {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            file_path: folder.to_string_lossy().into_owned(),
            watch_for_changes_override: Some(false),
            ..AssetPlugin::default()
        },
        ScenePlugin,
        TransformPlugin,
        ImagePlugin::default(),
        MeshPlugin,
        WorldSerializationPlugin,
        GltfPlugin::default(),
        BsnPlugin,
    ));
    crate::follow::start(&mut app);
    app.register_type::<House>()
        .init_resource::<Told>()
        .add_observer(
            |ready: bevy::ecs::observer::On<'_, '_, bevy::scene::Ready>,
             mut told: bevy::ecs::system::ResMut<'_, Told>| {
                told.0.push(ready.entity);
            },
        );
    app.finish();
    app.cleanup();
    Game { app, files: None }
}

#[test]
fn trial_scenes_and_models() -> Answer {
    let folder = tempfile::tempdir()?;
    let write = |name: &str, text: &str| fs::write(folder.path().join(name), text);
    let house = |rooms: u32| scene(&format!("#Top HOUSE {{ rooms: {rooms} }}"));
    write("one.bsn", &house(1))?;
    write("outer.bsn", ":\"one.bsn\" #Outer")?;
    write("rock.gltf", include_str!("rock.gltf"))?;
    let mut game = game(folder.path());
    let (one, outer) = (game.spawn("one.bsn")?, game.spawn("outer.bsn")?);
    let server = game.app.world().resource::<AssetServer>().clone();
    assert!(!server.watching_for_changes());
    let shape: Handle<Mesh> = server.load("rock.gltf#Mesh0/Primitive0");
    game.until(|world| world.resource::<Assets<Mesh>>().get(&shape).is_some())?;
    let count = |world: &bevy::ecs::world::World, shape: &Handle<Mesh>| {
        world
            .resource::<Assets<Mesh>>()
            .get(shape)
            .map(Mesh::count_vertices)
    };
    let before = count(game.app.world(), &shape);

    let begun = Instant::now();
    write("one.bsn", &house(22))?;
    game.until(|world| {
        [one, outer]
            .iter()
            .all(|it| world.get::<House>(*it).is_some_and(|it| it.rooms == 22))
    })?;
    eprintln!("TRIAL both scenes after {:?}", begun.elapsed());

    // The same model with its shape changed by a file that stands in it as text.
    let begun = Instant::now();
    let changed = include_str!("rock.gltf").replace("\"mode\": 4", "\"mode\": 0");
    eprintln!(
        "TRIAL model text differs: {}",
        changed != include_str!("rock.gltf")
    );
    write("rock.gltf", &format!("{changed} "))?;
    let events = game.until(|world| {
        let mut read =
            world.resource_mut::<bevy::ecs::message::Messages<bevy::asset::AssetEvent<Mesh>>>();
        let id = shape.id();
        read.drain().any(|event| event.is_modified(id))
    });
    eprintln!(
        "TRIAL model again: {events:?} after {:?}, {before:?}",
        begun.elapsed()
    );
    Ok(())
}

#[test]
fn trial_time_of_a_look() -> Answer {
    for count in [200_usize, 5_000, 50_000] {
        let folder = tempfile::tempdir()?;
        for at in 0..count {
            let inside = folder.path().join(format!("{}", at / 50));
            fs::create_dir_all(&inside)?;
            fs::write(inside.join(format!("{at}.bsn")), "#A")?;
        }
        let times: Vec<_> = (0..5)
            .map(|_| crate::follow::time_of_a_look(folder.path()))
            .collect();
        eprintln!("TRIAL {count}: {times:?}");
    }
    Ok(())
}
