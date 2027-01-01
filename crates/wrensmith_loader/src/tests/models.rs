// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A real glTF file in a scene. Its loader makes one `Gltf`, and everything else as a part with a name behind `#`.

use bevy::app::App;
use bevy::asset::{AssetServer, Handle, UntypedHandle};
use bevy::ecs::component::Component;
use bevy::ecs::reflect::ReflectComponent;
use bevy::gltf::{GltfMaterial, GltfMesh, GltfNode, GltfPlugin, GltfSkin};
use bevy::image::{Image, ImagePlugin};
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::mesh::{Mesh, MeshPlugin};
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

fn reads_models(app: &mut App) {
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
