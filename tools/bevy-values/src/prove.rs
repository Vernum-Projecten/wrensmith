// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starts a small game for each part that a person can add, as they would have it after "Add component".
//!
//! Each runs in a program of its own, because Bevy ends the whole program for some mistakes. `verdict` says what
//! counts as working. What a part needs for that stands in `prove.toml`.
//!
//! - `prove` tries all of them, and first some games with a mistake that it has to find.
//! - `prove <name in Bevy>` runs one and shows what it writes. `ready` behind it gets the camera ready first.
//! - `prove usual` runs the game without a part. A word for the camera can stand behind it.

mod verdict;

use std::any::{TypeId, type_name};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::process::{Child, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bevy::app::{App, PluginGroupBuilder, PluginsState};
use bevy::camera::RenderTarget;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, PipelineCache, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::renderer::{RenderAdapter, RenderAdapterInfo};
use bevy::render::{RenderApp, RenderPlugin};
use bevy::sprite_render::TilemapChunkTileData;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use verdict::{Became, Expected, LAST_WORD, Run, Said, complaints, has_to_fail, judge};

include!(concat!(env!("OUT_DIR"), "/parts.rs"));

/// A part of our list.
pub struct Tried {
    ty: &'static str,
    group: &'static str,
    place: &'static str,
    /// Why nobody tries it, or why nobody tries it with what `before` asks.
    untried: Option<&'static str>,
    /// What `before` asks of the camera.
    camera: &'static [&'static str],
    /// The thing that `before` asks for.
    on: Option<&'static str>,
    /// What goes wrong without `before`.
    without: Option<&'static str>,
    expected: Expected,
    needed: Option<Needed>,
    value: Option<fn(&mut World) -> Value>,
    has_code: bool,
    /// The lines for `main` of the game.
    code: fn(&mut App),
}

/// What the graphics card has to have.
pub struct Needed {
    abilities: &'static [&'static str],
    ways: &'static [&'static str],
    makers: &'static [&'static str],
}

/// A part that code of ours made.
struct Value {
    ty: TypeId,
    name: &'static str,
    add: Box<Add>,
}

/// Adds the part to the world, or to this thing in it.
type Add = dyn FnOnce(&mut World, Entity);

fn component<T: Component>(value: T) -> Value {
    Value {
        ty: TypeId::of::<T>(),
        name: type_name::<T>(),
        add: Box::new(|world, place| {
            world.entity_mut(place).insert(value);
        }),
    }
}

fn resource<T: Resource>(value: T) -> Value {
    Value {
        ty: TypeId::of::<T>(),
        name: type_name::<T>(),
        add: Box::new(|world, _| world.insert_resource(value)),
    }
}

/// So many pictures each game draws when its shaders are ready. Some mistakes only show then.
const PICTURES: usize = 30;
/// Shaders that take longer than this never come.
const SHADERS: Duration = Duration::from_secs(90);
/// A game that takes longer than this hangs.
const LONGEST: Duration = Duration::from_mins(3);
const AT_ONCE: usize = 4;
/// The word that gets the camera ready first.
const READY: &str = "ready";
/// The word for the game without a part.
const USUAL: &str = "usual";
/// The shortest sound that there is.
const SOUND: &[u8] = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data\0\0\0\0";

fn main() -> ExitCode {
    let mut words = env::args().skip(1);
    let (first, second) = (words.next(), words.next());
    let how = match first.as_deref() {
        None => return all(),
        Some(USUAL) => {
            let camera: Vec<&str> = second.iter().map(String::as_str).collect();
            run(None, false, &camera)
        }
        Some(ty) => match PLANTED
            .iter()
            .map(|(it, _)| it)
            .chain(PARTS)
            .find(|part| part.ty == ty)
        {
            Some(part) => {
                let is_ready = second.as_deref() == Some(READY);
                run(
                    Some(part),
                    is_ready,
                    if is_ready { part.camera } else { &[] },
                )
            }
            None => {
                eprintln!("not in our list: {ty}");
                return ExitCode::from(2);
            }
        },
    };
    how.map_or_else(|said| ExitCode::from(said as u8), |()| ExitCode::SUCCESS)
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

/// Runs the game, with one part or without any.
fn run(part: Option<&Tried>, is_ready: bool, camera: &[&str]) -> Result<(), Said> {
    if let Some(needed) = part.and_then(|part| part.needed.as_ref()) {
        // Bevy knows the graphics card once a game is ready, and then no code can come any more.
        let mut other = App::new();
        other.add_plugins(game().disable::<LogPlugin>());
        get_ready(&mut other);
        if !has(&other, needed) {
            return Err(Said::NotThisCard);
        }
    }
    let mut app = App::new();
    app.add_plugins(game());
    // Some parts belong to a shader or a state of the game itself.
    app.add_plugins(UiMaterialPlugin::<OwnShader>::default());
    app.init_state::<PartOfTheGame>();
    if let Some(part) = part {
        (part.code)(&mut app);
    }
    app.add_systems(Startup, scene);
    get_ready(&mut app);
    draw(&mut app)?;
    let view = view(app.world_mut());
    for need in camera {
        let mut view = app.world_mut().entity_mut(view);
        match *need {
            "no-smooth-edges" => view.insert(Msaa::Off),
            "depth" => view.insert(DepthPrepass),
            _ => unreachable!("`build.rs` knows the words"),
        };
    }
    draw(&mut app)?;
    let added = part.map(|part| add(part, is_ready, &mut app)).transpose()?;
    let mut drawn = 0;
    let begun = Instant::now();
    while drawn < PICTURES {
        draw(&mut app)?;
        drawn = if has_all_shaders(&app) { drawn + 1 } else { 0 };
        if drawn == 0 && begun.elapsed() > SHADERS {
            return Err(Said::StillWaits);
        }
    }
    if added
        .as_ref()
        .is_some_and(|added| !added.is_there(app.world()))
    {
        return Err(Said::TakenAway);
    }
    println!("{LAST_WORD}");
    match added {
        Some(added) if !added.is_known => Err(Said::NobodyKnowsIt),
        _ => Ok(()),
    }
}

/// Draws one picture, and hears when something wants to end the game.
fn draw(app: &mut App) -> Result<(), Said> {
    app.update();
    app.should_exit().map_or(Ok(()), |_| Err(Said::WantsToEnd))
}

/// A part that is in the game now.
struct Added {
    ty: TypeId,
    /// The thing that has it, or nothing for a part of the whole scene.
    place: Option<Entity>,
    /// Whether something in Bevy asked for it before.
    is_known: bool,
}

impl Added {
    fn is_there(&self, world: &World) -> bool {
        let Some(id) = world.components().get_id(self.ty) else {
            return false;
        };
        match self.place {
            Some(place) => world.get_entity(place).is_ok_and(|it| it.contains_id(id)),
            None => world.contains_resource_by_id(id),
        }
    }
}

/// Adds the part as a person would, with the start value of Bevy or with ours.
fn add(part: &Tried, is_ready: bool, app: &mut App) -> Result<Added, Said> {
    let is_of_the_scene = part.place == "scene";
    let place = (!is_of_the_scene).then(|| place_for(part, is_ready, app));
    // Bevy finds out with the next picture whether somebody can see the new things.
    draw(app)?;
    let nowhere = Entity::PLACEHOLDER;
    let added = |ty, world: &World| Added {
        ty,
        place,
        // A system, an observer or another part asked for it before anybody added one.
        is_known: world.components().get_id(ty).is_some(),
    };
    if let Some(value) = part.value {
        let value = value(app.world_mut());
        let short = |name: &str| {
            let name = name.split('<').next().unwrap_or(name);
            name.rsplit("::").next().unwrap_or(name).to_owned()
        };
        assert_eq!(
            short(value.name),
            short(part.ty),
            "prove.toml has a value of another type"
        );
        let added = added(value.ty, app.world());
        if is_of_the_scene && part.has_code && !added.is_there(app.world()) {
            return Err(Said::BroughtNothing);
        }
        (value.add)(app.world_mut(), place.unwrap_or(nowhere));
        return Ok(added);
    }
    let registry = app.world().resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let about = registry
        .get_with_type_path(part.ty)
        .ok_or(Said::NotRegistered)?;
    let added = added(about.type_id(), app.world());
    if about.data::<ReflectResource>().is_some() {
        // The code or Bevy itself puts it there.
        return if added.is_there(app.world()) {
            Ok(added)
        } else {
            Err(Said::BroughtNothing)
        };
    }
    let (Some(component), Some(start)) = (
        about.data::<ReflectComponent>(),
        about.data::<ReflectDefault>(),
    ) else {
        return Err(Said::NoStartValue);
    };
    let start = start.default();
    let mut place = app.world_mut().entity_mut(place.unwrap_or(nowhere));
    // The camera of the scene has some of them already, and then the pictures try that one.
    if !component.contains(&place) {
        component.insert(&mut place, &*start, &registry);
    }
    Ok(added)
}

/// Says whether Bevy waits for no shader. A thing is not drawn before that, and then nothing says what is wrong.
fn has_all_shaders(app: &App) -> bool {
    let world = app.get_sub_app(RenderApp).expect("Bevy draws").world();
    let shaders = world.resource::<PipelineCache>();
    shaders.waiting_pipelines().next().is_none()
}

/// A state of the game, for the parts that come and go with it.
#[derive(States, Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
enum PartOfTheGame {
    Menu,
    #[default]
    Plays,
}

/// A shader of the game, for the part that shows one in a menu.
#[derive(AsBindGroup, Asset, Clone, Debug, TypePath)]
struct OwnShader {}

impl UiMaterial for OwnShader {}

fn picture(world: &mut World) -> Handle<Image> {
    world.resource_mut::<Assets<Image>>().add(Image::default())
}

/// Returns the camera of the scene.
fn view(world: &mut World) -> Entity {
    let mut views = world.query_filtered::<Entity, With<View>>();
    views.single(world).expect("the scene has one camera")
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
fn place_for(part: &Tried, is_ready: bool, app: &mut App) -> Entity {
    let world = app.world_mut();
    match part.on.filter(|_| is_ready) {
        None => {}
        Some("camera") => return view(world),
        Some("flat camera") => {
            let picture = Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None);
            let picture = world.resource_mut::<Assets<Image>>().add(picture);
            let picture = RenderTarget::Image(picture.into());
            return world.spawn((Camera2d, picture)).id();
        }
        Some("text") => {
            let text = world.spawn(Text::new("a text")).id();
            return world.spawn(ChildOf(text)).id();
        }
        Some("tiles") => return world.spawn(TilemapChunkTileData(vec![None])).id(),
        Some("group with a button") => {
            let group = world.spawn((Node::default(), TabGroup::modal())).id();
            world.spawn((Node::default(), TabIndex(0), ChildOf(group)));
            return group;
        }
        Some(other) => unreachable!("no place has this name: {other}"),
    }
    let is_for_a_camera = ["camera", "effects"].contains(&part.group) || part.ty.contains("Camera");
    if is_for_a_camera {
        Ok(view(world))
    } else if ["look", "place", "tests"].contains(&part.group) {
        world.query_filtered::<Entity, With<Thing>>().single(world)
    } else {
        Ok(world.spawn(Transform::default()).id())
    }
    .expect("one of them")
}

/// Returns a picture with layers. Six are the sides of a sky, and another number are tiles.
fn layers(world: &mut World, count: u32) -> Handle<Image> {
    let size = Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: count,
    };
    let format = TextureFormat::Rgba8UnormSrgb;
    let mut picture = Image::new_fill(size, TextureDimension::D2, &[0; 4], format, default());
    let dimension = if count == 6 {
        TextureViewDimension::Cube
    } else {
        TextureViewDimension::D2Array
    };
    picture.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(dimension),
        ..default()
    });
    world.resource_mut::<Assets<Image>>().add(picture)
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

/// A part that every planted game has.
#[derive(Component)]
struct Planted;

const fn planted(ty: &'static str, code: fn(&mut App)) -> Tried {
    Tried {
        ty,
        group: "place",
        place: "add",
        untried: None,
        camera: &[],
        on: None,
        without: None,
        expected: Expected {
            alone: None,
            says: None,
        },
        needed: None,
        value: Some(|_| component(Planted)),
        has_code: true,
        code,
    }
}

/// Games with a mistake, and what `prove` has to say about each. Otherwise its answers mean nothing.
static PLANTED: &[(Tried, &str)] = &[
    (
        planted("planted::ends::Planted", |app| {
            app.add_systems(
                Update,
                |mut ends: MessageWriter<AppExit>, _: Single<&Planted>| {
                    ends.write(AppExit::error());
                },
            );
        }),
        "it ends the game",
    ),
    (
        planted("planted::leaves_early::Planted", |app| {
            app.add_systems(Update, |_: Single<&Planted>| std::process::exit(0));
        }),
        "before its last picture",
    ),
    (
        planted("planted::taken_away::Planted", |app| {
            app.add_systems(
                Update,
                |mut commands: Commands, it: Single<Entity, With<Planted>>| {
                    commands.entity(*it).remove::<Planted>();
                },
            );
        }),
        "not there any more",
    ),
    (
        planted("planted::warns::Planted", |app| {
            app.add_systems(Update, |_: Single<&Planted>| warn!("a planted warning"));
        }),
        "a planted warning",
    ),
    (
        planted("planted::panics::Planted", |app| {
            app.add_systems(Update, |_: Single<&Planted>| panic!("planted"));
        }),
        "panicked at",
    ),
    (
        planted("planted::nobody_knows_it::Planted", |_| {}),
        "nothing in Bevy knows it",
    ),
];

/// Tries every part that a person can add, each value of the whole scene, and what comes with code.
fn all() -> ExitCode {
    let mut usual = BTreeMap::new();
    let cameras: BTreeSet<&[&str]> = PARTS
        .iter()
        .map(|part| part.camera)
        .chain([&[][..]])
        .collect();
    for camera in cameras {
        let game = in_a_program([USUAL].into_iter().chain(camera.iter().copied()));
        let game = game.expect("this program starts");
        let became = judge(&game, &complaints(&game.text), Expected::default());
        assert_eq!(
            became,
            Became::Fine,
            "the game without a part, camera {camera:?}"
        );
        usual.insert(camera, complaints(&game.text));
    }
    for (part, finds) in PLANTED {
        let became = try_it(part, false, &usual);
        assert!(
            matches!(&became, Became::Wrong(why) if why.contains(finds)),
            "`prove` does not find a planted mistake: {}, {became:?}",
            part.ty
        );
    }
    let is_tried = |part: &&Tried| ["add", "scene"].contains(&part.place) || part.has_code;
    let parts: Vec<&Tried> = PARTS.iter().filter(is_tried).collect();
    let next = AtomicUsize::new(0);
    let became = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let Some(part) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let how = try_one(part, &usual);
                    became.lock().expect("no panic").push((part.ty, how));
                }
            });
        }
    });
    let mut became = became.into_inner().expect("no panic");
    became.sort_by_key(|(ty, _)| *ty);
    let (mut fine, mut wrong, mut not_tried) = (0, 0, 0);
    for (ty, how) in &became {
        match how {
            Became::Fine => fine += 1,
            Became::NotTried(why) => {
                not_tried += 1;
                println!("not tried, because {why}: {ty}");
            }
            Became::Wrong(why) => {
                wrong += 1;
                eprintln!("wrong, {ty}: {why}");
            }
        }
    }
    println!(
        "{} parts: {fine} fine, {wrong} wrong, {not_tried} not tried",
        became.len()
    );
    if wrong == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// What each game writes without a part, by its camera.
type Usual = BTreeMap<&'static [&'static str], BTreeSet<String>>;

/// Tries a part, and what our list says about it. A reason that is no longer true is wrong too.
fn try_one(part: &Tried, usual: &Usual) -> Became {
    let not_tried = |why: &str| Became::NotTried(why.to_owned());
    if let Some(without) = part.without {
        if let Err(became) = has_to_fail(try_it(part, false, usual), without) {
            return became;
        }
    } else if let Some(why) = part.untried {
        return not_tried(why);
    }
    match part.untried {
        Some(why) => not_tried(why),
        None => try_it(part, true, usual),
    }
}

fn try_it(part: &Tried, is_ready: bool, usual: &Usual) -> Became {
    let ready = is_ready.then_some(READY);
    let camera = if is_ready { part.camera } else { &[] };
    match in_a_program([part.ty].into_iter().chain(ready)) {
        Ok(run) => judge(&run, &usual[camera], part.expected),
        Err(error) => Became::Wrong(format!("the program did not run: {error}")),
    }
}

/// Runs this program for one game.
#[expect(
    clippy::disallowed_types,
    reason = "a tool of its own does not have the crates of the app"
)]
fn in_a_program<'a>(words: impl Iterator<Item = &'a str>) -> std::io::Result<Run> {
    let mut child = std::process::Command::new(env::current_exe()?)
        .args(words)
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
        let code = wait(&mut child)?;
        let text = [output, errors].map(|it| it.join().unwrap_or_default());
        Ok(Run {
            code,
            text: text.join("\n"),
        })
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
