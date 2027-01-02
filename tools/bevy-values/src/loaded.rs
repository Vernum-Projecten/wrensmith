// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A game with the whole of Bevy loads each part that `wrensmith_loader` adds, from a real scene.

use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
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

/// A part of a game that names a whole model, as no part of Bevy does.
#[derive(Component, Default, Reflect)]
#[reflect(Component, Default)]
#[type_path = "village"]
struct Prop {
    model: Handle<Gltf>,
}

/// The smallest picture, with one point.
const PICTURE: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\
    \0\0\0\rIDATx\xdac\xf8\xdf\xc0\xf0\x1f\0\x06\x80\x02\x7f\xcf\x12\x09\xf1\0\0\0\0IEND\xaeB`\x82";
const MODEL: &str = r#"{
    "asset": { "version": "2.0" },
    "nodes": [{ "name": "Trunk" }],
    "scenes": [{ "name": "Tree", "nodes": [0] }],
    "scene": 0
}"#;

/// The inspector writes a file like this, and it knows the kind of file by the name of its type. So one of each comes
/// from a real scene, and Bevy reads it.
#[test]
fn a_game_reads_a_file_of_each_kind_that_a_person_can_choose()
-> Result<(), Box<dyn std::error::Error>> {
    let parts: Parts = ours("parts.toml")?;
    let folder = tempfile::tempdir()?;
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/wrensmith/fonts/Inter-Regular.ttf"
    );
    fs::copy(font, folder.path().join("a.ttf"))?;
    fs::write(folder.path().join("a.wav"), SOUND)?;
    fs::write(folder.path().join("a.png"), PICTURE)?;
    fs::write(folder.path().join("a.gltf"), MODEL)?;
    let scene = "#Top bevy_sprite::sprite::Sprite { image: \"a.png\" }
        bevy_audio::audio::AudioPlayer<bevy_audio::audio_source::AudioSource>(\"a.wav\")
        bevy_text::text::TextFont { font: bevy_text::text::FontSource::Handle(\"a.ttf\") }
        bevy_world_serialization::components::WorldAssetRoot(\"a.gltf#Scene0\")
        village::Prop { model: \"a.gltf\" }";
    fs::write(folder.path().join("a.bsn"), scene)?;
    let mut app = game_with(&folder.path().to_string_lossy(), |app| {
        app.register_type::<Prop>();
    });
    let file: Handle<ScenePatch> = app.world().resource::<AssetServer>().load("a.bsn");
    let thing = app.world_mut().spawn(ScenePatchInstance(file.clone())).id();
    let begun = Instant::now();
    let found = loop {
        app.update();
        let found = named_by(app.world(), thing);
        let server = app.world().resource::<AssetServer>();
        let is_read = |(_, it): &(_, UntypedHandle)| server.is_loaded_with_dependencies(it);
        let is_done = found.as_ref().is_some_and(|all| all.iter().all(is_read));
        if is_done || begun.elapsed() > Duration::from_secs(30) {
            break found;
        }
    };
    let scenes = app.world().resource::<Assets<ScenePatch>>();
    let left_out = scenes.get(&file).and_then(LoadedScene::of);
    let left_out = left_out.map(|it| it.left_out().to_vec());
    let found = found.ok_or_else(|| format!("{left_out:?}"))?;
    let server = app.world().resource::<AssetServer>();
    for (of, handle) in &found {
        let state = server.load_state(handle);
        assert!(state.is_loaded(), "{of}: {state:?}");
    }
    let tried: BTreeSet<&str> = found.iter().map(|(of, _)| *of).collect();
    let listed: BTreeSet<&str> = parts.file.keys().map(String::as_str).collect();
    assert_eq!(tried, listed);
    Ok(())
}

/// A file that a value names, with what Bevy makes of it.
type Named = (&'static str, UntypedHandle);

/// Returns the files that the parts of a thing name, when all parts are there.
fn named_by(world: &World, thing: Entity) -> Option<Vec<Named>> {
    fn of<A: Asset>(handle: &Handle<A>) -> Named {
        (A::type_path(), handle.clone().untyped())
    }
    let thing = world.entity(thing);
    let FontSource::Handle(font) = &thing.get::<TextFont>()?.font else {
        return None;
    };
    Some(vec![
        of(&thing.get::<Sprite>()?.image),
        of(&thing.get::<AudioPlayer>()?.0),
        of(font),
        of(&thing.get::<WorldAssetRoot>()?.0),
        of(&thing.get::<Prop>()?.model),
    ])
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

/// A game on a graphics card with one camera, which has these parts of a file and `own` from the code. The file of a
/// sky is there, and nothing shows it yet.
fn game_with_a_camera(
    folder: &std::path::Path,
    camera: &str,
    own: impl FnOnce(&mut EntityWorldMut),
) -> Result<(App, Entity), Box<dyn std::error::Error>> {
    // The folder for temporary files is behind a link on macOS, and Bevy watches the real one.
    let folder = folder.canonicalize()?;
    let sky = "#Sky bevy_light::atmosphere::Atmosphere";
    fs::write(folder.join("sky.bsn"), sky)?;
    fs::write(folder.join("camera.bsn"), format!("#Camera {camera}"))?;
    let mut app = game_on(default(), &folder.to_string_lossy(), |_| {});
    let server = app.world().resource::<AssetServer>().clone();
    let world = app.world_mut();
    let picture = Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None);
    let picture = world.resource_mut::<Assets<Image>>().add(picture);
    let mut camera = world.spawn((
        Camera3d::default(),
        RenderTarget::Image(picture.into()),
        ScenePatchInstance(server.load("camera.bsn")),
    ));
    own(&mut camera);
    let camera = camera.id();
    Ok((app, camera))
}

/// The same with the sky.
fn game_with_a_sky(
    folder: &std::path::Path,
    camera: &str,
    own: impl FnOnce(&mut EntityWorldMut),
) -> Result<(App, Entity), Box<dyn std::error::Error>> {
    let (mut app, camera) = game_with_a_camera(folder, camera, own)?;
    let sky = app.world().resource::<AssetServer>().load("sky.bsn");
    app.world_mut().spawn(ScenePatchInstance(sky));
    Ok((app, camera))
}

fn wait_for_the_light(app: &mut App) -> bool {
    let begun = Instant::now();
    while !is_lit_by_the_sky(app) && begun.elapsed() < Duration::from_secs(60) {
        draw(app, 1);
    }
    draw(app, 20);
    is_lit_by_the_sky(app)
}

/// Bevy ends a game when the graphics card refuses something.
fn draw(app: &mut App, pictures: u32) {
    for _ in 0..pictures {
        app.update();
        assert_eq!(app.should_exit(), None, "the game goes on");
    }
}

/// Draws long enough for the shaders, without a look at the light.
fn draw_for_a_while(app: &mut App) {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(5) {
        draw(app, 1);
    }
}

const SHOWS_THE_SKY: &str = "bevy_pbr::atmosphere::AtmosphereSettings \
    bevy_light::probe::AtmosphereEnvironmentMapLight";

/// Somebody can delete the sky in the editor while the game runs and reads the file again. A camera still asks for its
/// light then.
#[test]
#[ignore = "it needs a graphics card"]
fn a_sky_can_go_and_come_back_while_the_game_runs() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let (mut app, _) = game_with_a_sky(folder.path(), SHOWS_THE_SKY, |_| {})?;
    for _ in 0..3 {
        assert!(wait_for_the_light(&mut app));
        let world = app.world_mut();
        let mut skies = world.query_filtered::<Entity, With<bevy::light::Atmosphere>>();
        let sky = skies.single(world)?;
        world.despawn(sky);
        draw(&mut app, 20);
        let sky = app.world().resource::<AssetServer>().load("sky.bsn");
        app.world_mut().spawn(ScenePatchInstance(sky));
    }
    Ok(())
}

/// Bevy ends the game for a picture of the sky that is no square.
#[test]
#[ignore = "it needs a graphics card"]
fn a_light_of_the_sky_without_equal_sides_lights_the_game() -> Result<(), Box<dyn std::error::Error>>
{
    let folder = tempfile::tempdir()?;
    let camera = format!("{SHOWS_THE_SKY} {{ size: glam::UVec2 {{ x: 256, y: 128 }} }}");
    let (mut app, _) = game_with_a_sky(folder.path(), &camera, |_| {})?;
    assert!(wait_for_the_light(&mut app));
    Ok(())
}

/// Bevy would draw the light of the sky into the pictures of the person, and end the game for that.
#[test]
#[ignore = "it needs a graphics card"]
fn a_camera_with_a_light_of_its_own_keeps_it() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let (mut app, camera) = game_with_a_sky(folder.path(), SHOWS_THE_SKY, |camera| {
        let mut picture = Image::new_fill(
            Extent3d {
                width: 32,
                height: 32,
                depth_or_array_layers: 6,
            },
            TextureDimension::D2,
            &[0; 8],
            TextureFormat::Rgba16Float,
            RenderAssetUsages::all(),
        );
        picture.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        let picture = camera.world_scope(|world| {
            let mut pictures = world.resource_mut::<Assets<Image>>();
            pictures.add(picture)
        });
        camera.insert(EnvironmentMapLight {
            diffuse_map: picture.clone(),
            specular_map: picture,
            intensity: 7.5,
            ..default()
        });
    })?;
    draw_for_a_while(&mut app);
    let light = app.world().get::<EnvironmentMapLight>(camera);
    assert_eq!(light.map(|light| light.intensity), Some(7.5));
    Ok(())
}

/// Bevy ends the game for the light of the sky while no camera draws the sky, with and without another camera.
#[test]
#[ignore = "it needs a graphics card"]
fn a_camera_that_is_switched_on_later_gets_the_light_of_the_sky()
-> Result<(), Box<dyn std::error::Error>> {
    for has_another in [false, true] {
        let folder = tempfile::tempdir()?;
        let (mut app, camera) = game_with_a_sky(folder.path(), SHOWS_THE_SKY, |camera| {
            camera.insert(Camera {
                is_active: false,
                ..default()
            });
            if has_another {
                let target = camera.get::<RenderTarget>().cloned();
                camera.world_scope(|world| {
                    world.spawn((Camera3d::default(), target.unwrap_or_default()));
                });
            }
        })?;
        draw_for_a_while(&mut app);
        switch(&mut app, camera, true)?;
        assert!(wait_for_the_light(&mut app), "{has_another}");
        // And off and on again.
        switch(&mut app, camera, false)?;
        draw(&mut app, 20);
        switch(&mut app, camera, true)?;
        draw(&mut app, 20);
    }
    Ok(())
}

fn switch(app: &mut App, camera: Entity, is_on: bool) -> Result<(), &'static str> {
    let mut camera = app
        .world_mut()
        .get_mut::<Camera>(camera)
        .ok_or("a camera")?;
    camera.is_active = is_on;
    Ok(())
}

/// Two cameras show the sky, and one of them is switched off. Bevy can take the empty pictures of that one.
#[test]
#[ignore = "it needs a graphics card"]
fn the_light_of_the_sky_is_not_black_beside_a_camera_that_is_off()
-> Result<(), Box<dyn std::error::Error>> {
    for is_first_off in [false, true] {
        let folder = tempfile::tempdir()?;
        let (mut app, first) = game_with_a_sky(folder.path(), SHOWS_THE_SKY, |_| {})?;
        switch(&mut app, first, !is_first_off)?;
        let server = app.world().resource::<AssetServer>().clone();
        let world = app.world_mut();
        world.spawn(DirectionalLight::default());
        let target = world.get::<RenderTarget>(first).cloned();
        let second = world.spawn((
            Camera3d::default(),
            Camera {
                is_active: is_first_off,
                ..default()
            },
            target.ok_or("a picture")?,
            ScenePatchInstance(server.load("camera.bsn")),
        ));
        let second = second.id();
        assert!(wait_for_the_light(&mut app));
        draw_for_a_while(&mut app);
        let on = if is_first_off { second } else { first };
        let world = app.world_mut();
        let light = world
            .get::<GeneratedEnvironmentMapLight>(on)
            .ok_or("a light")?;
        let sky = light.environment_map.clone();
        let seen = Arc::new(AtomicUsize::new(0));
        let sees = seen.clone();
        world
            .spawn(Readback::texture(sky))
            .observe(move |read: On<ReadbackComplete>| {
                let bright = read.data.iter().filter(|byte| **byte != 0).count();
                sees.store(bright, Ordering::SeqCst);
            });
        draw_for_a_while(&mut app);
        // Six pictures of 128 by 128, with 8 bytes for a colour. A black one has only its opacity.
        let bytes = seen.load(Ordering::SeqCst);
        assert!(
            (400_000..=786_432).contains(&bytes),
            "{is_first_off}: {bytes}"
        );
    }
    Ok(())
}

/// A menu without a sky, its camera goes off, and a level with a sky comes.
#[test]
#[ignore = "it needs a graphics card"]
fn a_sky_that_comes_while_no_camera_draws_waits_with_its_light()
-> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let (mut app, camera) = game_with_a_camera(folder.path(), SHOWS_THE_SKY, |_| {})?;
    draw_for_a_while(&mut app);
    switch(&mut app, camera, false)?;
    draw(&mut app, 20);
    let sky = app.world().resource::<AssetServer>().load("sky.bsn");
    app.world_mut().spawn(ScenePatchInstance(sky));
    draw_for_a_while(&mut app);
    switch(&mut app, camera, true)?;
    assert!(wait_for_the_light(&mut app));
    Ok(())
}

/// Bevy gives a sky its place below the scene only once, and a file that is read again must not lose it.
#[test]
fn a_sky_stays_around_the_scene_when_its_file_is_read_again()
-> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    // The folder for temporary files is behind a link on macOS, and Bevy watches the real one.
    let file = folder.path().canonicalize()?.join("a.bsn");
    let sky = |radius: u32| {
        format!("#Sky bevy_light::atmosphere::Atmosphere {{ inner_radius: {radius}.0 }}")
    };
    fs::write(&file, sky(50))?;
    let folder = file.parent().ok_or("a folder")?;
    let mut app = game(&folder.to_string_lossy());
    let scene: Handle<ScenePatch> = app.world().resource::<AssetServer>().load("a.bsn");
    let thing = app.world_mut().spawn(ScenePatchInstance(scene)).id();
    for radius in [50_u32, 60, 70] {
        let begun = Instant::now();
        let mut written = Instant::now();
        fs::write(&file, sky(radius))?;
        let is_there = |app: &App| {
            let sky = app.world().get::<bevy::light::Atmosphere>(thing);
            sky.is_some_and(|sky| sky.inner_radius == radius as f32)
        };
        while !is_there(&app) && begun.elapsed() < Duration::from_secs(30) {
            app.update();
            // A busy system can lose the news of one change.
            if written.elapsed() > Duration::from_secs(5) {
                fs::write(&file, sky(radius))?;
                written = Instant::now();
            }
        }
        (0..3).for_each(|_| app.update());
        let place = app.world().get::<GlobalTransform>(thing).ok_or("a place")?;
        assert_eq!(place.translation(), Vec3::Y * -(radius as f32));
    }
    Ok(())
}

/// Bevy ends the game for these numbers, and a slip of the finger is enough to write one.
#[test]
fn a_number_that_would_end_the_game_is_put_right() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let scene =
        "#Camera bevy_camera_controller::pan_camera::PanCamera { min_zoom: 5.0, max_zoom: 3.0 }";
    fs::write(folder.path().join("a.bsn"), scene)?;
    let mut app = game(&folder.path().to_string_lossy());
    let file: Handle<ScenePatch> = app.world().resource::<AssetServer>().load("a.bsn");
    let thing = app.world_mut().spawn(ScenePatchInstance(file)).id();
    let pans = |app: &App| {
        let camera = app
            .world()
            .get::<bevy::camera_controller::pan_camera::PanCamera>(thing);
        camera.is_some()
    };
    let begun = Instant::now();
    while !pans(&app) && begun.elapsed() < Duration::from_secs(30) {
        app.update();
    }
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
