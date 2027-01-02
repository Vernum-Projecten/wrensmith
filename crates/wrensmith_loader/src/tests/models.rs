// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A real glTF file in a scene. Its loader makes one `Gltf`, and everything else as a part with a name behind `#`.

use bevy::app::App;
use bevy::asset::{Asset, AssetServer, Handle, UntypedHandle};
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::name::Name;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::world::World;
use bevy::gltf::{GltfMaterial, GltfMesh, GltfNode, GltfPlugin, GltfSkin};
use bevy::image::{Image, ImagePlugin};
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::mesh::{Mesh, Mesh3d, MeshPlugin};
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::world_serialization::{WorldAssetRoot, WorldSerializationPlugin};

use super::{Answer, Game, House, scene};
use crate::host::Why;

const ROCK: &str = include_str!("rock.gltf");
const MODEL: &str = "bevy_world_serialization::components::WorldAssetRoot";

/// One of each kind that the loader of glTF makes.
#[derive(Clone, Component, Debug, Default, Reflect)]
#[reflect(Component, Default)]
struct Pieces {
    mesh: Handle<GltfMesh>,
    node: Handle<GltfNode>,
    skin: Handle<GltfSkin>,
    bones: Handle<SkinnedMeshInverseBindposes>,
    material: Handle<GltfMaterial>,
    shape: Handle<Mesh>,
    picture: Handle<Image>,
}

pub(super) fn reads_models(app: &mut App) {
    app.add_plugins((
        ImagePlugin::default(),
        MeshPlugin,
        WorldSerializationPlugin,
        GltfPlugin::default(),
    ))
    .register_type::<WorldAssetRoot>()
    .register_type::<Pieces>();
}

#[test]
fn a_model_shows_in_the_game() -> Answer {
    let text = scene(&format!("#Top {MODEL}(\"models/rock.gltf#Scene0\")"));
    let files = [("a.bsn", &*text), ("models/rock.gltf", ROCK)];
    let mut game = Game::with(&files, reads_models)?;
    game.spawn("a.bsn")?;
    assert_eq!(game.left_out("a.bsn"), []);
    game.until(|world| super::named(world, "Rock").is_some())?;
    Ok(())
}

#[test]
fn each_part_of_a_model_is_loaded() -> Answer {
    let text = scene(
        "#Top wrensmith_loader::tests::models::Pieces {
            mesh: \"rock.gltf#Mesh0\", node: \"rock.gltf#Node0\", skin: \"rock.gltf#Skin0\",
            bones: \"rock.gltf#Skin0/InverseBindMatrices\", material: \"rock.gltf#Material0\",
            shape: \"rock.gltf#Mesh0/Primitive0\", picture: \"rock.gltf#Texture0\",
        }",
    );
    let mut game = Game::with(&[("a.bsn", &text), ("rock.gltf", ROCK)], reads_models)?;
    let top = game.spawn("a.bsn")?;
    assert_eq!(game.left_out("a.bsn"), []);
    let pieces = game.get::<Pieces>(top).ok_or("the pieces")?;
    let all: [UntypedHandle; 7] = [
        pieces.mesh.untyped(),
        pieces.node.untyped(),
        pieces.skin.untyped(),
        pieces.bones.untyped(),
        pieces.material.untyped(),
        pieces.shape.untyped(),
        pieces.picture.untyped(),
    ];
    game.until(|world| {
        let server = world.resource::<AssetServer>();
        all.iter().all(|piece| server.is_loaded(piece))
    })?;
    Ok(())
}

/// A kind of file that the game forgot to add.
#[derive(Asset, Clone, Debug, Default, Reflect)]
struct Forgotten;

#[derive(Clone, Component, Debug, Default, Reflect)]
#[reflect(Component, Default)]
struct Needs(Handle<Forgotten>);

/// Bevy panics for such a file, also when it has a loader.
#[test]
fn a_part_of_a_kind_without_its_plugin_leaves_the_rest() -> Answer {
    const SHAPE: &str = "bevy_mesh::components::Mesh3d";
    const NEEDS: &str = "wrensmith_loader::tests::models::Needs";
    for part in [SHAPE, NEEDS] {
        let text = scene(&format!(
            "#Top HOUSE {{ rooms: 3 }} {part}(\"rock.gltf#Mesh0/Primitive0\")"
        ));
        let files = [("a.bsn", &*text), ("rock.gltf", ROCK)];
        let mut game = Game::with(&files, |app| {
            app.add_plugins((
                ImagePlugin::default(),
                WorldSerializationPlugin,
                GltfPlugin::default(),
            ))
            .register_type::<Mesh3d>()
            .register_type::<Needs>();
        })?;
        let top = game.spawn("a.bsn")?;
        assert_eq!(game.get::<House>(top).ok_or("a house")?.rooms, 3);
        assert_eq!(game.left_out("a.bsn"), [Why::NoLoader], "{part}");
    }
    Ok(())
}

#[test]
fn a_model_in_a_scene_in_a_scene_shows_each_time() -> Answer {
    let top = scene("#Top CHILDREN [ :\"rock.bsn\" -- :\"rock.bsn\" ]");
    let rock = scene(&format!("#Inside {MODEL}(\"rock.gltf#Scene0\")"));
    let files = [("a.bsn", &*top), ("rock.bsn", &rock), ("rock.gltf", ROCK)];
    let mut game = Game::with(&files, reads_models)?;
    game.spawn("a.bsn")?;
    assert_eq!(game.left_out("a.bsn"), []);
    game.until(|world| count(world, "Rock") == 2)?;
    Ok(())
}

#[test]
fn a_model_that_another_one_replaces_goes() -> Answer {
    let text = |file: &str| scene(&format!("#Top {MODEL}(\"{file}#Scene0\")"));
    let other = ROCK.replace("\"Rock\"", "\"Other\"");
    let files = [
        ("a.bsn", &*text("rock.gltf")),
        ("rock.gltf", ROCK),
        ("other.gltf", &other),
    ];
    let mut game = Game::with(&files, reads_models)?;
    game.spawn("a.bsn")?;
    game.until(|world| count(world, "Rock") == 1)?;
    game.change("a.bsn", &text("other.gltf"), |world| {
        count(world, "Other") == 1 && count(world, "Rock") == 0
    })
}

#[test]
fn a_model_that_the_file_has_no_more_goes_and_the_things_of_the_game_stay() -> Answer {
    let text = scene(&format!("#Top LAMP {MODEL}(\"rock.gltf#Scene0\")"));
    let files = [("a.bsn", &*text), ("rock.gltf", ROCK)];
    let mut game = Game::with(&files, reads_models)?;
    let top = game.spawn("a.bsn")?;
    game.until(|world| count(world, "Rock") == 1)?;
    let own = game.app.world_mut().spawn(ChildOf(top)).id();
    game.change("a.bsn", &scene("#Top LAMP"), |world| {
        count(world, "Rock") == 0
    })?;
    assert_eq!(game.children(top), [own]);
    // It comes back as at the start.
    game.change("a.bsn", &text, |world| count(world, "Rock") == 1)
}

/// Bevy makes the things of a changed model again, and must not do it for one that is gone.
#[test]
fn a_changed_model_does_not_come_back_where_the_file_has_it_no_more() -> Answer {
    let text = scene(&format!("#Top {MODEL}(\"rock.gltf#Scene0\")"));
    let files = [("a.bsn", &*text), ("b.bsn", &text), ("rock.gltf", ROCK)];
    for is_removed in [false, true] {
        let mut game = Game::with(&files, reads_models)?;
        let top = game.spawn("a.bsn")?;
        game.spawn("b.bsn")?;
        game.until(|world| count(world, "Rock") == 2)?;
        game.change("a.bsn", "#Top", |world| count(world, "Rock") == 1)?;
        if is_removed {
            game.app.world_mut().despawn(top);
        }
        let changed = ROCK.replace("\"Rock\"", "\"Other\"");
        game.change("rock.gltf", &changed, |world| count(world, "Other") > 0)?;
        for _ in 0..5 {
            game.app.update();
        }
        assert_eq!(count(game.app.world_mut(), "Other"), 1);
    }
    Ok(())
}

fn count(world: &mut World, name: &str) -> usize {
    let mut names = world.query::<&Name>();
    names.iter(world).filter(|it| it.as_str() == name).count()
}

/// The plugin for models is there, and these files are none that it loads.
#[test]
fn a_model_that_nothing_loads_leaves_the_rest() -> Answer {
    for file in ["rock.unknown#Scene0", "rock#Scene0", "rock.gltf"] {
        let text = scene(&format!("#Top HOUSE {{ rooms: 3 }} {MODEL}(\"{file}\")"));
        let mut game = Game::with(&[("a.bsn", &text), ("rock.gltf", ROCK)], reads_models)?;
        let top = game.spawn("a.bsn")?;
        assert_eq!(game.get::<House>(top).ok_or("a house")?.rooms, 3);
        let notes = game.notes("a.bsn");
        let notes: Vec<_> = notes.iter().map(|it| (&*it.what, it.why.clone())).collect();
        assert_eq!(notes, [(file, Why::NoLoader)]);
    }
    Ok(())
}
