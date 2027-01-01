// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A game with the whole of Bevy loads each part that `wrensmith_loader` adds, from a real scene.

use std::collections::BTreeSet;
use std::fs;
use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::{RenderApp, RenderPlugin};
use bevy::scene::{Ready, ScenePatch, ScenePatchInstance};
use bevy::winit::WinitPlugin;
use wrensmith_loader::BsnPlugin;
use wrensmith_loader::host::LoadedScene;
use wrensmith_loader::parts::FEATURES;
use wrensmith_loader::values::find_type;

use crate::ours;
use crate::parts::Parts;

/// Each part, what a file says of it, and a piece of the value that the game has then.
const IN_A_FILE: &[(&str, &str, &str)] = &[
    (
        "bevy_audio::audio::AudioPlayer<bevy_audio::audio_source::AudioSource>",
        "(\"a.wav\")",
        "a.wav",
    ),
    ("bevy_camera::visibility::NoAutoAabb", "", ""),
    (
        "bevy_camera_controller::free_camera::FreeCamera",
        " { walk_speed: 7.5, vertical_movement_axis: \
         bevy_camera_controller::free_camera::VerticalMovementAxis::Local }",
        "vertical_movement_axis: Local",
    ),
    (
        "bevy_camera_controller::pan_camera::PanCamera",
        " { key_up: None, zoom_target: bevy_camera_controller::pan_camera::ZoomTarget::Cursor }",
        "zoom_target: Cursor",
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::controller::component::PanOrbitCamera",
        " { zoom_limits: bevy_camera_controller::pan_orbit_camera::controller::zoom::ZoomLimits \
         { max_size_per_pixel: 7.5 } }",
        "max_size_per_pixel: 7.5",
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicator",
        " { enabled: false }",
        "enabled: false",
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::extensions::independent_skybox::IndependentSkybox",
        " { brightness: 7.5 }",
        "brightness: 7.5",
    ),
    (
        "bevy_core_pipeline::oit::OrderIndependentTransparencySettings",
        " { alpha_threshold: 0.25 }",
        "alpha_threshold: 0.25",
    ),
    (
        "bevy_dev_tools::easy_camera::CameraMovement",
        " { translation: glam::Vec3 { x: 7.5 } }",
        "7.5",
    ),
    (
        "bevy_light::atmosphere::Atmosphere",
        " { inner_radius: 7.5 }",
        "inner_radius: 7.5",
    ),
    (
        "bevy_light::directional_light::SunDisk",
        " { intensity: 7.5 }",
        "intensity: 7.5",
    ),
    (
        "bevy_light::probe::AtmosphereEnvironmentMapLight",
        " { intensity: 7.5 }",
        "intensity: 7.5",
    ),
    (
        "bevy_pbr::atmosphere::AtmosphereSettings",
        " { sky_max_samples: 7 }",
        "sky_max_samples: 7",
    ),
    ("bevy_pbr::decal::forward::ForwardDecal", "", ""),
    (
        "bevy_post_process::effect_stack::lens_distortion::LensDistortion",
        " { intensity: 0.25 }",
        "intensity: 0.25",
    ),
    (
        "bevy_text::cursor::TextCursorStyle",
        " { selection_radius: 0.25 }",
        "selection_radius: 0.25",
    ),
    ("bevy_text::text::Strikethrough", "", ""),
    ("bevy_text::text::Underline", "", ""),
];

/// Two moments of silence, as the smallest file of sound.
const SOUND: &[u8] = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\0\0\0";

fn game(folder: &str) -> App {
    game_with(folder, |_| {})
}

/// A game without a window and a graphics card. It does `more` after its plugins.
fn game_with(folder: &str, more: impl FnOnce(&mut App)) -> App {
    let card = WgpuSettings {
        backends: None,
        ..default()
    };
    game_on(card, folder, more)
}

fn game_on(card: WgpuSettings, folder: &str, more: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins
            .build()
            .disable::<WinitPlugin>()
            .disable::<LogPlugin>()
            // A test looks at what is drawn.
            .disable::<PipelinedRenderingPlugin>()
            .set(AssetPlugin {
                file_path: folder.to_owned(),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(card)),
                ..default()
            }),
        BsnPlugin,
    ));
    more(&mut app);
    app.finish();
    app.cleanup();
    app
}

/// Says what the thing has of a part, when it has it.
fn value(world: &World, registry: &TypeRegistry, thing: Entity, part: &str) -> Option<String> {
    let (kind, _) = find_type(registry, part)?;
    let value = kind
        .data::<ReflectComponent>()?
        .reflect(world.entity(thing))?;
    Some(format!("{value:?}"))
}

#[test]
fn a_game_loads_each_part_that_bevy_does_not_list() -> Result<(), Box<dyn std::error::Error>> {
    let parts: Parts = ours("parts.toml")?;
    let with_loader = parts
        .part
        .iter()
        .filter(|(_, part)| !part.loader.is_empty());
    let with_loader: BTreeSet<&str> = with_loader.map(|(name, _)| name.as_str()).collect();
    let tried: BTreeSet<&str> = IN_A_FILE.iter().map(|(name, ..)| *name).collect();
    assert_eq!(tried, with_loader);
    // The loader says which feature is missing, and the app writes it. Both have to name the same one.
    let in_loader: BTreeSet<&str> = FEATURES.iter().map(|(name, ..)| *name).collect();
    assert_eq!(in_loader, with_loader);
    for (name, feature, _) in FEATURES {
        assert_eq!(parts.part[*name].loader, [*feature], "{name}");
    }

    let folder = tempfile::tempdir()?;
    for (at, (name, values, _)) in IN_A_FILE.iter().enumerate() {
        fs::write(
            folder.path().join(format!("{at}.bsn")),
            format!("#Top {name}{values}"),
        )?;
    }
    fs::write(folder.path().join("a.wav"), SOUND)?;
    let mut app = game(&folder.path().to_string_lossy());
    let registry = app.world().resource::<AppTypeRegistry>().clone();
    for (at, (name, _, expected)) in IN_A_FILE.iter().enumerate() {
        let scene: Handle<ScenePatch> = {
            let server = app.world().resource::<AssetServer>();
            server.load(format!("{at}.bsn"))
        };
        let thing = app
            .world_mut()
            .spawn(ScenePatchInstance(scene.clone()))
            .id();
        let begun = Instant::now();
        let found = loop {
            app.update();
            let found = value(app.world(), &registry.read(), thing, name);
            if found.is_some() || begun.elapsed() > Duration::from_secs(30) {
                break found;
            }
        };
        let scenes = app.world().resource::<Assets<ScenePatch>>();
        let left_out = scenes.get(&scene).and_then(LoadedScene::of);
        let left_out = left_out.map(|it| it.left_out().to_vec());
        let state = app.world().resource::<AssetServer>().load_state(&scene);
        let found = found.ok_or_else(|| format!("{name}: {state:?}, {left_out:?}"))?;
        assert!(found.contains(expected), "{name}: {found}");
        assert_eq!(left_out.as_deref(), Some(&[][..]), "{name}");
        app.world_mut().despawn(thing);
    }
    Ok(())
}

/// Runs something with the part of ours that stands in the place of `SunDisk`.
fn with_sun(app: &mut App, thing: Entity, run: impl FnOnce(&ReflectComponent, EntityWorldMut)) {
    let registry = app.world().resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let sun = registry.get_with_type_path("bevy_light::directional_light::SunDisk");
    let sun = sun.and_then(|kind| kind.data::<ReflectComponent>());
    run(sun.expect("a part"), app.world_mut().entity_mut(thing));
}

fn shown(app: &App, thing: Entity) -> Option<f32> {
    let sun = app.world().get::<bevy::light::SunDisk>(thing);
    sun.map(|sun| sun.intensity)
}

fn set(value: Option<Mut<dyn Reflect>>, to: f32) {
    let mut value = value.expect("a value");
    let value = value.reflect_mut().as_struct().expect("fields");
    let field = value.field_mut("intensity").expect("a field");
    field.try_apply(&to).expect("a number");
}

/// The one of Bevy has the values of ours, whoever changes them, and goes with it.
#[test]
fn the_part_of_bevy_follows_ours() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let sun = "#Sun bevy_light::directional_light::SunDisk { intensity: 2.0 }";
    fs::write(folder.path().join("a.bsn"), sun)?;
    let mut app = game(&folder.path().to_string_lossy());
    let file: Handle<ScenePatch> = app.world().resource::<AssetServer>().load("a.bsn");
    let thing = app.world_mut().spawn(ScenePatchInstance(file)).id();
    let begun = Instant::now();
    while shown(&app, thing).is_none() && begun.elapsed() < Duration::from_secs(30) {
        app.update();
    }
    assert_eq!(shown(&app, thing), Some(2.0));
    assert!(app.world().get::<DirectionalLight>(thing).is_some());
    // A system of the game changes ours.
    with_sun(&mut app, thing, |sun, mut thing| {
        set(sun.reflect_mut(&mut thing), 3.0)
    });
    app.update();
    assert_eq!(shown(&app, thing), Some(3.0));
    // What the game does to the one of Bevy stays until ours changes again.
    let world = app.world_mut();
    let mut own = world
        .get_mut::<bevy::light::SunDisk>(thing)
        .ok_or("a sun")?;
    own.intensity = 9.0;
    app.update();
    app.update();
    assert_eq!(shown(&app, thing), Some(9.0));
    with_sun(&mut app, thing, |sun, mut thing| {
        set(sun.reflect_mut(&mut thing), 4.0)
    });
    app.update();
    assert_eq!(shown(&app, thing), Some(4.0));
    with_sun(&mut app, thing, |sun, mut thing| sun.remove(&mut thing));
    assert_eq!(shown(&app, thing), None);
    Ok(())
}

/// What the code of a game says over a file wins, for the one of Bevy too (ADR 0049).
#[test]
fn the_code_of_a_game_wins_over_the_file() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let sun = "#Sun bevy_light::directional_light::SunDisk { intensity: 2.0 }";
    fs::write(folder.path().join("a.bsn"), sun)?;
    fs::write(folder.path().join("b.bsn"), sun)?;
    let mut app = game(&folder.path().to_string_lossy());
    let loaded: [Handle<ScenePatch>; 2] =
        ["a.bsn", "b.bsn"].map(|file| app.world().resource::<AssetServer>().load(file));
    let world = app.world_mut();
    let around = bsn! { :"a.bsn" bevy::light::SunDisk { intensity: 7.0 } };
    let around = world.queue_spawn_scene(around).id();
    let watched = world.spawn(ScenePatchInstance(loaded[1].clone())).id();
    world.entity_mut(watched).observe(
        |ready: On<Ready>, mut suns: Query<&mut bevy::light::SunDisk>| {
            if let Ok(mut sun) = suns.get_mut(ready.entity) {
                sun.intensity = 8.0;
            }
        },
    );
    let begun = Instant::now();
    while [around, watched]
        .iter()
        .any(|it| shown(&app, *it).is_none())
        && begun.elapsed() < Duration::from_secs(30)
    {
        app.update();
    }
    for _ in 0..3 {
        app.update();
    }
    let found = [around, watched].map(|it| shown(&app, it));
    assert_eq!(found, [Some(7.0), Some(8.0)]);
    Ok(())
}

/// Whether a camera takes its light from a sky that is drawn. Bevy keeps the type for itself.
fn is_lit_by_the_sky(app: &App) -> bool {
    let world = app.sub_app(RenderApp).world();
    let mut all = world.components().iter_registered();
    let kind = all.find(|(_, info)| {
        info.name()
            .to_string()
            .ends_with("AtmosphereProbeBindGroups")
    });
    let archetypes = world.archetypes();
    kind.is_some_and(|(kind, _)| {
        archetypes
            .iter()
            .any(|one| one.contains(kind) && !one.is_empty())
    })
}

/// Somebody can delete the sky in the editor while the game runs and reads the file again. A camera still asks for its
/// light then.
#[test]
#[ignore = "it needs a graphics card"]
fn a_sky_can_go_and_come_back_while_the_game_runs() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    fs::write(
        folder.path().join("sky.bsn"),
        "#Sky bevy_light::atmosphere::Atmosphere",
    )?;
    fs::write(
        folder.path().join("camera.bsn"),
        "#Camera bevy_pbr::atmosphere::AtmosphereSettings bevy_light::probe::AtmosphereEnvironmentMapLight",
    )?;
    let mut app = game_on(default(), &folder.path().to_string_lossy(), |_| {});
    let server = app.world().resource::<AssetServer>().clone();
    let world = app.world_mut();
    let picture = Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None);
    let picture = world.resource_mut::<Assets<Image>>().add(picture);
    world.spawn((
        Camera3d::default(),
        RenderTarget::Image(picture.into()),
        ScenePatchInstance(server.load("camera.bsn")),
    ));
    for _ in 0..3 {
        let sky = app
            .world_mut()
            .spawn(ScenePatchInstance(server.load("sky.bsn")))
            .id();
        let begun = Instant::now();
        while !is_lit_by_the_sky(&app) && begun.elapsed() < Duration::from_secs(60) {
            app.update();
        }
        assert!(is_lit_by_the_sky(&app));
        for _ in 0..20 {
            app.update();
        }
        let world = app.world_mut();
        assert!(world.get::<bevy::light::Atmosphere>(sky).is_some());
        world.despawn(sky);
        for _ in 0..20 {
            app.update();
        }
    }
    Ok(())
}

/// Bevy ends the game for these numbers, and a slip of the finger is enough to write one.
#[test]
fn a_number_that_would_end_the_game_is_put_right() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let scene = "#Camera bevy_camera_controller::pan_camera::PanCamera { min_zoom: 5.0, max_zoom: 3.0 }
        bevy_light::probe::AtmosphereEnvironmentMapLight { size: glam::UVec2 { x: 3000000000, y: 128 } }";
    fs::write(folder.path().join("a.bsn"), scene)?;
    let mut app = game(&folder.path().to_string_lossy());
    let file: Handle<ScenePatch> = app.world().resource::<AssetServer>().load("a.bsn");
    let thing = app.world_mut().spawn(ScenePatchInstance(file)).id();
    let size = |app: &App| {
        let light = app
            .world()
            .get::<bevy::light::AtmosphereEnvironmentMapLight>(thing);
        light.map(|light| light.size)
    };
    let begun = Instant::now();
    while size(&app).is_none() && begun.elapsed() < Duration::from_secs(30) {
        app.update();
    }
    assert_eq!(size(&app), Some(UVec2::new(4096, 128)));
    let camera = app
        .world()
        .get::<bevy::camera_controller::pan_camera::PanCamera>(thing);
    let camera = camera.ok_or("a camera")?;
    assert_eq!((camera.min_zoom, camera.max_zoom), (5.0, 5.0));
    Ok(())
}

/// A planet without a place is below the scene, as in Bevy, and it has air.
#[test]
fn a_sky_has_the_air_of_the_earth() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let sky = "#Sky bevy_light::atmosphere::Atmosphere { inner_radius: 50.0 }";
    fs::write(folder.path().join("a.bsn"), sky)?;
    let mut app = game(&folder.path().to_string_lossy());
    let file: Handle<ScenePatch> = app.world().resource::<AssetServer>().load("a.bsn");
    let skies = [(); 2].map(|()| app.world_mut().spawn(ScenePatchInstance(file.clone())).id());
    let begun = Instant::now();
    let real = |app: &App, sky| app.world().get::<bevy::light::Atmosphere>(sky).cloned();
    while real(&app, skies[1]).is_none() && begun.elapsed() < Duration::from_secs(30) {
        app.update();
    }
    app.update();
    let [one, two] = skies.map(|sky| real(&app, sky).expect("a sky"));
    assert_eq!(one.medium, two.medium);
    let media = app
        .world()
        .resource::<Assets<bevy::light::atmosphere::ScatteringMedium>>();
    assert!(media.contains(&one.medium));
    let place = app
        .world()
        .get::<GlobalTransform>(skies[0])
        .ok_or("a place")?;
    assert_eq!(place.translation(), Vec3::new(0.0, -50.0, 0.0));
    Ok(())
}

/// What Bevy says itself in a later version, here said by the game.
#[derive(Component, Default, Reflect)]
#[reflect(Component, Default, no_auto_register)]
#[type_path = "bevy_light::directional_light"]
struct SunDisk {
    intensity: f32,
}

#[test]
fn a_part_that_is_known_already_stays_the_only_one() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let sun = "#Sun bevy_light::directional_light::SunDisk { intensity: 2.0 }";
    fs::write(folder.path().join("a.bsn"), sun)?;
    let mut app = game_with(&folder.path().to_string_lossy(), |app| {
        app.register_type::<SunDisk>();
    });
    let file: Handle<ScenePatch> = app.world().resource::<AssetServer>().load("a.bsn");
    let thing = app.world_mut().spawn(ScenePatchInstance(file)).id();
    let begun = Instant::now();
    let found = loop {
        app.update();
        let sun = app.world().get::<SunDisk>(thing);
        if sun.is_some() || begun.elapsed() > Duration::from_secs(30) {
            break sun.map(|sun| sun.intensity);
        }
    };
    assert_eq!(found, Some(2.0));
    app.update();
    assert_eq!(shown(&app, thing), None);
    Ok(())
}
