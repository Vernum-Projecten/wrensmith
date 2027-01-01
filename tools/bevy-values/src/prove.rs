// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starts a small game for each part that a person can add, as they would have it after "Add component".
//!
//! Each runs in a program of its own, because Bevy ends the whole program for some mistakes. `verdict` says what
//! counts as working. What a part needs for that stands in `prove.toml`.
//!
//! - `prove` tries all of them, and first some games with a mistake that it has to find.
//! - `prove only <name in Bevy>` judges that one, or a few.
//! - `prove <name in Bevy>` runs one and shows what it writes. `ready` behind it does first what `before` asks, and
//!   `without-code` leaves out its lines for `main` too.
//! - `prove usual` runs the game without a part. A place and words for the camera can stand behind it.

mod places;
mod readers;
mod verdict;

use std::any::{TypeId, type_name};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::process::{Child, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bevy::app::{App, PluginGroupBuilder, PluginsState};
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{AsBindGroup, PipelineCache};
use bevy::render::renderer::{RenderAdapter, RenderAdapterInfo};
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use verdict::{Became, Expected, LAST_WORD, Run, Said, complaints, has_to_fail, judge};

// Our list writes some values by these names.
use bevy::camera::primitives::CubemapLayout::CrossVertical;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::ui_widgets::ControlOrientation::Vertical;

use places::{asset, layers, place, scene, view};

include!(concat!(env!("OUT_DIR"), "/parts.rs"));

/// A part of our list.
pub struct Tried {
    ty: &'static str,
    /// Where a person meets it: `add`, `scene` and so on.
    used: &'static str,
    /// The thing that a person adds it to. A part of the whole scene has none.
    on: Option<&'static str>,
    /// The thing that `before` asks for.
    ready_on: Option<&'static str>,
    /// Why nobody tries it, or why nobody tries it with what `before` asks.
    untried: Option<&'static str>,
    /// What `before` asks of the camera.
    camera: &'static [&'static str],
    /// What goes wrong without `before`.
    without: Option<&'static str>,
    /// What the thing has to have as well.
    beside: &'static [&'static str],
    /// A piece of the name of the system that reads it.
    read_by: Option<&'static str>,
    /// Why it also works without its lines for `main`.
    without_code: Option<&'static str>,
    expected: Expected,
    needed: Option<Needed>,
    value: Option<fn(&mut World) -> Value>,
    /// What a person chose first, because `before` asks for it.
    ready_value: Option<fn(&mut World) -> Value>,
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

/// Changes a value of the whole scene that has to stay the same one, because others in Bevy hold on to it.
fn changed<T: Resource>(change: fn(&T)) -> Value {
    Value {
        ty: TypeId::of::<T>(),
        name: type_name::<T>(),
        add: Box::new(move |world, _| change(world.resource::<T>())),
    }
}

/// So many pictures each game draws when its shaders are ready. Some mistakes only show then.
const PICTURES: usize = 30;
/// Shaders that take longer than this never come.
const SHADERS: Duration = Duration::from_secs(90);
/// A game that takes longer than this hangs.
const LONGEST: Duration = Duration::from_mins(3);
const AT_ONCE: usize = 4;
/// The word that judges a few.
const ONLY: &str = "only";
/// The word that does first what `before` asks.
const READY: &str = "ready";
/// The word that leaves out the lines for `main`.
const WITHOUT_CODE: &str = "without-code";
/// The word for the game without a part. The place and the needs of the camera stand behind it.
const USUAL: &str = "usual";
/// The shortest sound that there is.
const SOUND: &[u8] = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data\0\0\0\0";

fn main() -> ExitCode {
    let mut words = env::args().skip(1);
    let first = words.next();
    let rest: Vec<String> = words.collect();
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    let how = match first.as_deref() {
        None => return judged(&[]),
        Some(ONLY) => return judged(&rest),
        Some(USUAL) => {
            let (on, camera) = rest.split_first().unwrap_or((&"", &[]));
            run(&Game {
                part: None,
                on: Some(*on).filter(|on| !on.is_empty()),
                camera,
                is_ready: false,
                has_code: false,
            })
        }
        Some(ty) => {
            let planted = PLANTED.iter().map(|(it, _)| it);
            let Some(part) = planted.chain(PARTS).find(|part| part.ty == ty) else {
                eprintln!("not in our list: {ty}");
                return ExitCode::from(2);
            };
            run(&Game::with(part, rest.first().copied()))
        }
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

/// A small game.
struct Game<'a> {
    part: Option<&'a Tried>,
    /// The thing that gets the part.
    on: Option<&'a str>,
    /// What the camera of the scene gets first.
    camera: &'a [&'a str],
    /// Whether a person did what `before` asks.
    is_ready: bool,
    has_code: bool,
}

impl<'a> Game<'a> {
    fn with(part: &'a Tried, how: Option<&str>) -> Self {
        let is_ready = matches!(how, Some(READY | WITHOUT_CODE));
        Self {
            part: Some(part),
            on: part.ready_on.filter(|_| is_ready).or(part.on),
            camera: if is_ready { part.camera } else { &[] },
            is_ready,
            has_code: how != Some(WITHOUT_CODE),
        }
    }

    /// The words that make the same game without the part.
    fn usual(&self) -> Vec<&'a str> {
        let on = self.on.unwrap_or_default();
        [on].into_iter()
            .chain(self.camera.iter().copied())
            .collect()
    }
}

/// Runs the game.
fn run(how: &Game<'_>) -> Result<(), Said> {
    let part = how.part;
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
    if let Some(part) = part.filter(|_| how.has_code) {
        (part.code)(&mut app);
    }
    app.add_systems(Startup, scene);
    get_ready(&mut app);
    draw(&mut app)?;
    let view = view(app.world_mut());
    for need in how.camera {
        let mut view = app.world_mut().entity_mut(view);
        match *need {
            "no-smooth-edges" => view.insert(Msaa::Off),
            "depth" => view.insert(DepthPrepass),
            _ => unreachable!("`build.rs` knows the words"),
        };
    }
    draw(&mut app)?;
    let on = how.on.map(|name| place(name, app.world_mut()));
    // Bevy finds out with the next picture whether somebody can see the new things.
    draw(&mut app)?;
    let added = part.map(|part| add(part, how, on, &mut app)).transpose()?;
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
    let (Some(part), Some(added)) = (part, added) else {
        return Ok(());
    };
    // Bevy can read a part without having heard of it before, and then `read_by` says so.
    if !added.is_known && part.read_by.is_none() {
        return Err(Said::NobodyKnowsIt);
    }
    if part.expected.alone.is_none() && !is_read(&app, part, &added) {
        return Err(Said::NobodyReadsIt);
    }
    Ok(())
}

/// Says whether something in Bevy reads the part where it stands.
fn is_read(app: &App, part: &Tried, added: &Added) -> bool {
    let (Some(place), Some(id)) = (added.place, app.world().components().get_id(added.ty)) else {
        // Nobody can put a value of the whole scene in a wrong place.
        return true;
    };
    if !readers::has_beside(app, part.beside, place) {
        println!("prove: the thing has to have {:?} too", part.beside);
        return false;
    }
    if let Some(name) = part.read_by {
        return !readers::named(app, name).is_empty();
    }
    if readers::is_read_there(app, id, place) {
        return true;
    }
    let name = part.ty.split('<').next().unwrap_or(part.ty);
    let name = name.rsplit("::").next().unwrap_or(name);
    for system in readers::named(app, name) {
        println!("prove: this system has the name of the part: {system}");
    }
    false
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
fn add(part: &Tried, how: &Game<'_>, place: Option<Entity>, app: &mut App) -> Result<Added, Said> {
    let is_of_the_scene = part.used == "scene";
    let nowhere = Entity::PLACEHOLDER;
    let added = |ty, world: &World| Added {
        ty,
        place,
        // A system, an observer or another part asked for it before anybody added one.
        is_known: world.components().get_id(ty).is_some(),
    };
    let ready = part.ready_value.filter(|_| how.is_ready);
    if let Some(value) = ready.or(part.value) {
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
        used: "add",
        on: Some("empty"),
        ready_on: None,
        untried: None,
        camera: &[],
        without: None,
        beside: &[],
        read_by: None,
        without_code: None,
        expected: Expected {
            alone: None,
            says: None,
        },
        needed: None,
        value: Some(|_| component(Planted)),
        ready_value: None,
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
    (
        planted("planted::on_the_wrong_thing::Planted", |app| {
            app.add_systems(Update, |_: Query<&Planted, With<Camera>>| {});
        }),
        "no system reads it on this thing",
    ),
    (
        Tried {
            on: Some("shape"),
            value: Some(|_| component(bevy::ui_render::UiAntiAlias::Off)),
            beside: &["Camera3d"],
            read_by: Some("extract_ui_camera_view"),
            ..planted("planted::for_a_camera_on_a_shape::Planted", |_| {})
        },
        "no system reads it on this thing",
    ),
    (
        Tried {
            on: Some("camera"),
            value: Some(|_| component(EnvironmentMapLight::default())),
            ..planted("planted::a_sky_without_pictures::Planted", |_| {})
        },
        "expects dimension = Cube",
    ),
    (
        Tried {
            on: Some("camera among shapes for rays"),
            value: Some(|_| component(bevy::solari::pathtracer::Pathtracer::default())),
            needed: Some(FOR_RAYS),
            ..planted("planted::rays_on_a_usual_camera::Planted", |app| {
                app.add_plugins(bevy::solari::pathtracer::PathtracingPlugin);
            })
        },
        "Validation",
    ),
];

/// Tries every part that a person can add, each value of the whole scene, and what comes with code.
fn judged(only: &[&str]) -> ExitCode {
    let is_tried = |part: &&Tried| ["add", "scene"].contains(&part.used) || part.has_code;
    let is_asked = |part: &&Tried| only.is_empty() || only.contains(&part.ty);
    let parts: Vec<&Tried> = PARTS.iter().filter(is_tried).filter(is_asked).collect();
    if parts.len() < only.len() {
        eprintln!("not each of them is in our list, or `prove` does not try it");
        return ExitCode::from(2);
    }
    let planted = if only.is_empty() { PLANTED } else { &[] };
    let games = parts
        .iter()
        .copied()
        .chain(planted.iter().map(|(part, _)| part));
    let games = games.flat_map(|part| [None, Some(READY)].map(|how| Game::with(part, how).usual()));
    let games: BTreeSet<Vec<&str>> = games.collect();
    let usual = beside_each_other(&games.into_iter().collect::<Vec<_>>(), |words| {
        let run = in_a_program([USUAL].into_iter().chain(words.iter().copied()));
        let run = run.expect("this program starts");
        let complaints = complaints(&run.text);
        let became = judge(&run, &complaints, Expected::default());
        assert_eq!(became, Became::Fine, "the game without a part, {words:?}");
        (words.clone(), complaints)
    });
    let usual: Usual = usual.into_iter().collect();
    for (part, finds) in planted {
        let became = try_it(part, None, &usual);
        if let Became::NotTried(why) = &became {
            println!(
                "a planted mistake was not tried, because {why}: {}",
                part.ty
            );
            continue;
        }
        assert!(
            matches!(&became, Became::Wrong(why) if why.contains(finds)),
            "`prove` does not find a planted mistake: {}, {became:?}",
            part.ty
        );
    }
    let mut became = beside_each_other(&parts, |part| (part.ty, try_one(part, &usual)));
    became.sort_by_key(|(ty, _)| *ty);
    let (mut fine, mut wrong, mut not_tried) = (0, 0, 0);
    for (ty, how) in &became {
        match how {
            Became::Fine => fine += 1,
            Became::NotTried(why) => {
                not_tried += 1;
                println!("not tried, because {why}: {ty}");
                if !NOT_TRIED.contains(ty) {
                    wrong += 1;
                    eprintln!("wrong, {ty}: nobody said in `not_tried` that this one may stay out");
                }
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

/// Does this for each of them, with a few programs at once.
fn beside_each_other<T: Sync, R: Send>(of: &[T], does: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let Some(one) = of.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = does(one);
                    done.lock().expect("no panic").push(result);
                }
            });
        }
    });
    done.into_inner().expect("no panic")
}

/// What each game writes without a part, by its place and its camera.
type Usual = BTreeMap<Vec<&'static str>, BTreeSet<String>>;

/// Tries a part, and what our list says about it. A reason that is no longer true is wrong too.
fn try_one(part: &'static Tried, usual: &Usual) -> Became {
    let not_tried = |why: &str| Became::NotTried(why.to_owned());
    if let Some(without) = part.without {
        if let Err(became) = has_to_fail(try_it(part, None, usual), without) {
            return became;
        }
    } else if let Some(why) = part.untried {
        return not_tried(why);
    }
    if let Some(why) = part.untried {
        return not_tried(why);
    }
    let became = try_it(part, Some(READY), usual);
    if became != Became::Fine || !part.has_code {
        return became;
    }
    let works = try_it(part, Some(WITHOUT_CODE), usual) == Became::Fine;
    match part.without_code {
        None if works => Became::Wrong("it also works without its code".to_owned()),
        Some(_) if !works => Became::Wrong(
            "it does not work without its code, so `without_code` is not true".to_owned(),
        ),
        _ => became,
    }
}

fn try_it(part: &'static Tried, how: Option<&str>, usual: &Usual) -> Became {
    match in_a_program([part.ty].into_iter().chain(how)) {
        Ok(run) => judge(&run, &usual[&Game::with(part, how).usual()], part.expected),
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
