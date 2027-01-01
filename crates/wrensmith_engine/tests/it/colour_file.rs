// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A game without anything of ours reads the file of a colour (#421).

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bevy::DefaultPlugins;
use bevy::app::{App, PluginGroup as _, Startup};
use bevy::asset::{AssetPlugin, AssetServer, Assets, Handle};
use bevy::color::ColorToPacked as _;
use bevy::ecs::name::Name;
use bevy::ecs::system::Commands;
use bevy::ecs::world::World;
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::scene::{CommandsSceneExt as _, bsn};
use bevy::window::{ExitCondition, WindowPlugin};
use wrensmith_loader::BsnPlugin;
use wrensmith_project::{ProjectRoot, colours};

const ORANGE: [u8; 3] = [0xff, 0x88, 0x00];

/// A game without a window and without a graphics card.
fn game(folder: &Path) -> App {
    let mut app = App::new();
    let without_a_window = WindowPlugin {
        primary_window: None,
        exit_condition: ExitCondition::DontExit,
        ..WindowPlugin::default()
    };
    let without_a_card = RenderPlugin {
        render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
            backends: None,
            ..WgpuSettings::default()
        })),
        ..RenderPlugin::default()
    };
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: folder.join("assets").display().to_string(),
                ..AssetPlugin::default()
            })
            .set(without_a_window)
            .set(without_a_card),
    );
    app
}

fn colour_of(material: &Handle<StandardMaterial>, world: &World) -> Option<[u8; 3]> {
    let materials = world.resource::<Assets<StandardMaterial>>();
    let [red, green, blue, _] = materials.get(material)?.base_color.to_srgba().to_u8_array();
    Some([red, green, blue])
}

#[test]
fn a_plain_bevy_app_reads_a_file_with_only_a_material() {
    let folder = tempfile::tempdir().unwrap();
    let root = ProjectRoot::open(folder.path()).unwrap();
    let file = colours::bring(&root, Path::new("assets"), ORANGE).unwrap();
    let mut app = game(folder.path());
    app.finish();
    app.cleanup();
    let server = app.world().resource::<AssetServer>().clone();
    let orange: Handle<StandardMaterial> = server.load(format!("{file}#Material0/std"));
    let start = Instant::now();
    while !server.is_loaded(&orange) {
        let state = server.load_state(&orange);
        assert!(!state.is_failed(), "{state:?}");
        assert!(start.elapsed() < Duration::from_secs(30), "{state:?}");
        app.update();
        thread::sleep(Duration::from_millis(5));
    }
    app.update();
    assert_eq!(colour_of(&orange, app.world()), Some(ORANGE));
}

/// The game has our library for scenes and nothing for colours.
#[test]
fn a_game_gives_each_shape_of_a_scene_its_own_colour() {
    const BLUE: [u8; 3] = [0x20, 0x40, 0xc0];
    let folder = tempfile::tempdir().unwrap();
    let root = ProjectRoot::open(folder.path()).unwrap();
    let shapes = [("Box", ORANGE), ("Ball", BLUE)].map(|(name, colour)| {
        let file = colours::bring(&root, Path::new("assets"), colour).unwrap();
        format!(
            "#{name}\nbevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>(\"{file}#Material0/std\")\n"
        )
    });
    fs::write(folder.path().join("assets/two.bsn"), shapes.join("--\n")).unwrap();
    let mut app = game(folder.path());
    app.add_plugins(BsnPlugin);
    app.add_systems(Startup, |mut commands: Commands<'_, '_>| {
        commands.queue_spawn_scene(bsn! { :"two.bsn" });
    });
    app.finish();
    app.cleanup();
    let start = Instant::now();
    let mut found = Vec::new();
    while found.len() < 2 {
        assert!(start.elapsed() < Duration::from_secs(30), "{found:?}");
        app.update();
        thread::sleep(Duration::from_millis(5));
        let mut shapes = app
            .world_mut()
            .query::<(&Name, &MeshMaterial3d<StandardMaterial>)>();
        let shapes = shapes.iter(app.world());
        found = shapes
            .filter_map(|(name, material)| {
                Some((name.to_string(), colour_of(&material.0, app.world())?))
            })
            .collect();
    }
    found.sort();
    assert_eq!(
        found,
        [("Ball".to_owned(), BLUE), ("Box".to_owned(), ORANGE)]
    );
}
