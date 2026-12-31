// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starts a small game for each part that a person can add, as they would have it after "Add component".
//!
//! Each runs in a program of its own, because Bevy ends the whole program for some mistakes. A part fails when
//! that game ends early, when Bevy writes an error, or when nothing in Bevy knows the part. A reason for that is
//! `before` in our list, or a graphics card that `runs_on` asks for and this computer does not have.
//!
//! - `prove` tries all of them.
//! - `prove <name in Bevy>` runs one and shows what it writes. `ready` behind it gets the camera ready first.

use std::any::TypeId;
use std::env;
use std::process::{Child, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bevy::app::{App, PluginGroupBuilder, PluginsState};
use bevy::camera::RenderTarget;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{PipelineCache, TextureFormat};
use bevy::render::renderer::{RenderAdapter, RenderAdapterInfo};
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

include!(concat!(env!("OUT_DIR"), "/parts.rs"));

/// A part of our list.
pub struct Tried {
    ty: &'static str,
    group: &'static str,
    place: &'static str,
    read: &'static str,
    before: Option<&'static str>,
    alone: Option<&'static str>,
    camera: &'static [&'static str],
    needed: Option<Needed>,
    /// The lines for `main` of the game.
    code: fn(&mut App),
    has_code: bool,
}

/// What the graphics card has to have.
pub struct Needed {
    abilities: &'static [&'static str],
    ways: &'static [&'static str],
    makers: &'static [&'static str],
}

/// So many pictures each game draws when its shaders are ready. Some mistakes only show then.
const PICTURES: usize = 30;
/// A game that takes longer than this hangs.
const LONGEST: Duration = Duration::from_mins(3);
const AT_ONCE: usize = 4;
/// The word that gets the camera ready first.
const READY: &str = "ready";

/// How the program for one part says what happened, beside 0 for a good end.
mod said {
    pub const NOT_THIS_CARD: u8 = 77;
    pub const NO_START_VALUE: u8 = 78;
    pub const NOBODY_KNOWS_IT: u8 = 79;
    pub const BROUGHT_NOTHING: u8 = 80;
}

fn main() -> ExitCode {
    match env::args().nth(1) {
        Some(ty) => match PARTS.iter().find(|part| part.ty == ty) {
            Some(part) => ExitCode::from(run(part, env::args().nth(2).as_deref() == Some(READY))),
            None => {
                eprintln!("not in our list: {ty}");
                ExitCode::from(2)
            }
        },
        None => all(),
    }
}

/// Returns the usual game without a window.
fn game() -> PluginGroupBuilder {
    let window = WindowPlugin {
        primary_window: None,
        exit_condition: ExitCondition::DontExit,
        ..default()
    };
    let plugins = DefaultPlugins.build().disable::<WinitPlugin>();
    // Without it, a picture is ready when `update` comes back.
    let plugins = plugins.disable::<PipelinedRenderingPlugin>();
    let render = RenderPlugin {
        synchronous_pipeline_compilation: true,
        ..default()
    };
    plugins.set(window).set(render)
}

/// Gets a game ready to draw.
fn get_ready(app: &mut App) {
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
}

/// Runs the game with one part.
fn run(part: &Tried, is_camera_ready: bool) -> u8 {
    if let Some(needed) = &part.needed {
        // Bevy knows the graphics card once a game is ready, and then no code can come any more.
        let mut other = App::new();
        other.add_plugins(game().disable::<LogPlugin>());
        get_ready(&mut other);
        if !has(&other, needed) {
            return said::NOT_THIS_CARD;
        }
    }
    let mut app = App::new();
    app.add_plugins(game());
    (part.code)(&mut app);
    app.add_systems(Startup, scene);
    if is_camera_ready {
        let camera = part.camera;
        app.add_systems(
            PostStartup,
            move |mut commands: Commands, view: Single<Entity, With<View>>| {
                let mut view = commands.entity(*view);
                for need in camera {
                    match *need {
                        "no-smooth-edges" => view.insert(Msaa::Off),
                        "depth" => view.insert(DepthPrepass),
                        _ => unreachable!("`check` knows the words"),
                    };
                }
            },
        );
    }
    get_ready(&mut app);
    app.update();
    app.update();

    let registry = app.world().resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let Some(about) = registry.get_with_type_path(part.ty) else {
        return said::NO_START_VALUE;
    };
    let is_known = knows(app.world(), about.type_id());
    if about.data::<ReflectResource>().is_some() {
        // The code or Bevy itself puts it there.
        let id = app.world().components().get_id(about.type_id());
        if !id.is_some_and(|id| app.world().contains_resource_by_id(id)) {
            return said::BROUGHT_NOTHING;
        }
    } else if let (Some(component), Some(start)) = (
        about.data::<ReflectComponent>(),
        about.data::<ReflectDefault>(),
    ) {
        let start = start.default();
        let place = place_for(part, &mut app);
        let mut place = app.world_mut().entity_mut(place);
        // The camera of the scene has some of them already, and then the pictures try that one.
        if !component.contains(&place) {
            component.insert(&mut place, &*start, &registry);
        }
    } else {
        return said::NO_START_VALUE;
    }
    drop(registry);
    let mut drawn = 0;
    while drawn < PICTURES {
        app.update();
        drawn = if has_all_shaders(&app) { drawn + 1 } else { 0 };
    }
    if is_known { 0 } else { said::NOBODY_KNOWS_IT }
}

/// Says whether Bevy waits for no shader. A thing is not drawn before that, and then nothing says what is wrong.
fn has_all_shaders(app: &App) -> bool {
    let world = app.get_sub_app(RenderApp).expect("Bevy draws").world();
    let shaders = world.resource::<PipelineCache>();
    shaders.waiting_pipelines().next().is_none()
}

/// Says whether a system, an observer or another part asked for it before anybody added one.
fn knows(world: &World, ty: TypeId) -> bool {
    let components = world.components();
    components.get_id(ty).is_some()
}

#[derive(Component)]
struct View;

#[derive(Component)]
struct Thing;

/// A thing, a lamp and a camera that draws into a picture.
fn scene(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let picture = Image::new_target_texture(256, 256, TextureFormat::Rgba8UnormSrgb, None);
    commands.spawn((
        Camera3d::default(),
        RenderTarget::Image(images.add(picture).into()),
        Transform::from_xyz(0.0, 2.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
        View,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::default())),
        MeshMaterial3d(materials.add(StandardMaterial::default())),
        Thing,
    ));
    commands.spawn((PointLight::default(), Transform::from_xyz(2.0, 4.0, 2.0)));
}

/// Finds what a person would add the part to.
fn place_for(part: &Tried, app: &mut App) -> Entity {
    let world = app.world_mut();
    let is_for_a_camera = ["camera", "effects"].contains(&part.group) || part.ty.contains("Camera");
    if is_for_a_camera {
        world.query_filtered::<Entity, With<View>>().single(world)
    } else if ["look", "place", "tests"].contains(&part.group) {
        world.query_filtered::<Entity, With<Thing>>().single(world)
    } else {
        Ok(world.spawn(Transform::default()).id())
    }
    .expect("one of them")
}

/// Says whether this graphics card has what a part needs.
fn has(app: &App, needed: &Needed) -> bool {
    let world = app.get_sub_app(RenderApp).expect("Bevy draws").world();
    let abilities = world.resource::<RenderAdapter>().features();
    let abilities: Vec<&str> = abilities.iter_names().map(|(name, _)| name).collect();
    let about = world.resource::<RenderAdapterInfo>();
    let way = about.backend.to_string();
    let maker = match about.vendor {
        0x1002 => "amd",
        0x106b => "apple",
        0x8086 => "intel",
        0x10de => "nvidia",
        _ => "",
    };
    needed.abilities.iter().all(|it| abilities.contains(it))
        && (needed.ways.is_empty() || needed.ways.contains(&way.as_str()))
        && (needed.makers.is_empty() || needed.makers.contains(&maker))
}

/// What became of a part.
enum Became {
    Fine,
    Wrong(String),
    /// It needs something that this run does not have.
    NotTried(&'static str),
}

/// Tries every part that a person can add by itself, and what comes with code.
fn all() -> ExitCode {
    let is_tried = |part: &&Tried| part.read == "listed" && (part.place == "add" || part.has_code);
    let parts: Vec<&Tried> = PARTS.iter().filter(is_tried).collect();
    let next = AtomicUsize::new(0);
    let became = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let Some(part) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let how = try_one(part);
                    became.lock().expect("no panic").push((part.ty, how));
                }
            });
        }
    });
    let mut became = became.into_inner().expect("no panic");
    became.sort_by_key(|(ty, _)| *ty);
    let (mut fine, mut wrong) = (0, 0);
    for (ty, how) in &became {
        match how {
            Became::Fine => fine += 1,
            Became::NotTried(why) => println!("not tried, {why}: {ty}"),
            Became::Wrong(why) => {
                wrong += 1;
                eprintln!("{ty}: {why}");
            }
        }
    }
    println!("{} parts: {fine} fine, {wrong} wrong", became.len());
    if wrong == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Tries a part, and what our list says about it. A reason that is no longer true is wrong too.
fn try_one(part: &Tried) -> Became {
    if !part.camera.is_empty() {
        return match (try_it(part, false), try_it(part, true)) {
            (Became::Wrong(_), end) => end,
            (Became::Fine, _) => Became::Wrong("it works without what `before` asks".to_owned()),
            (end, _) => end,
        };
    }
    match (try_it(part, false), part.before) {
        (Became::Wrong(_), Some(_)) => Became::Fine,
        (Became::Fine, Some(_)) => Became::Wrong("it works without what `before` asks".to_owned()),
        (end, _) => end,
    }
}

fn try_it(part: &Tried, is_camera_ready: bool) -> Became {
    let (code, text) = match in_a_program(part.ty, is_camera_ready) {
        Ok(ended) => ended,
        Err(error) => return Became::Wrong(format!("the program did not run: {error}")),
    };
    let errors: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("ERROR") || line.contains("panicked"))
        .collect();
    let because = match (code.map(u8::try_from), part.alone) {
        (Some(Ok(said::NOT_THIS_CARD)), _) => {
            return Became::NotTried("this graphics card cannot show it");
        }
        (Some(Ok(said::NO_START_VALUE)), _) => {
            return Became::NotTried("Bevy has no start value for it");
        }
        (Some(Ok(said::BROUGHT_NOTHING)), _) => "nothing puts it there, so its code is missing",
        (Some(Ok(said::NOBODY_KNOWS_IT)), None) => {
            "nothing in Bevy knows it, so its code is missing"
        }
        (Some(Ok(0)), Some(_)) => "something in Bevy knows it by now, so `alone` is not true",
        (Some(Ok(0 | said::NOBODY_KNOWS_IT)), _) if errors.is_empty() => return Became::Fine,
        (Some(Ok(0 | said::NOBODY_KNOWS_IT)), _) => "Bevy writes errors",
        (None, _) => "the game hangs",
        (Some(_), _) => "the game ends",
    };
    let last = errors.first().copied().unwrap_or_default();
    Became::Wrong(format!("{because}. {}", last.trim()))
}

/// Runs this program for one part. Returns its end, or nothing when it hangs, and what it wrote.
#[expect(
    clippy::disallowed_types,
    reason = "a tool of its own does not have the crates of the app"
)]
fn in_a_program(ty: &str, is_camera_ready: bool) -> std::io::Result<(Option<i32>, String)> {
    let mut child = std::process::Command::new(env::current_exe()?)
        .arg(ty)
        .args(is_camera_ready.then_some(READY))
        .env("NO_COLOR", "1")
        .env("RUST_BACKTRACE", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let output = child.stdout.take().expect("a pipe");
    let errors = child.stderr.take().expect("a pipe");
    std::thread::scope(|scope| {
        let output = scope.spawn(|| text_of(output));
        let errors = scope.spawn(|| text_of(errors));
        let ended = wait(&mut child)?;
        let text = [output, errors].map(|it| it.join().unwrap_or_default());
        Ok((ended, text.concat()))
    })
}

fn text_of(mut from: impl std::io::Read) -> String {
    let mut bytes = Vec::new();
    drop(from.by_ref().read_to_end(&mut bytes));
    String::from_utf8_lossy(&bytes).into_owned()
}

fn wait(child: &mut Child) -> std::io::Result<Option<i32>> {
    let begun = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            // A signal has no number of its own.
            return Ok(Some(status.code().unwrap_or(-1)));
        }
        if begun.elapsed() > LONGEST {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
