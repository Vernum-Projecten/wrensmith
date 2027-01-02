// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small game without pictures, that spawns scene files on the ways of Bevy.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a failed assertion ends the test"
)]

mod follow;
mod limits;
mod models;
mod random;
mod reload;
mod settings;
mod values;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use async_channel::Sender;
use bevy::app::{App, TaskPoolPlugin};
use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::asset::io::{AssetSourceBuilder, AssetSourceEvent, AssetSourceId, AssetWatcher};
use bevy::asset::{Asset, AssetApp as _, AssetPlugin, AssetServer, Assets, Handle, LoadState};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::name::Name;
use bevy::ecs::observer::On;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::ResMut;
use bevy::ecs::world::World;
use bevy::math::Vec3;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{Reflect, TypePath};
use bevy::scene::{Ready, ScenePatch, ScenePatchInstance, ScenePlugin, WorldSceneExt as _, bsn};
use bevy::transform::TransformPlugin;
use bevy::transform::components::{GlobalTransform, Transform};

use crate::BsnPlugin;
use crate::host::{LeftOut, LoadedScene, Why};

type Answer = Result<(), Box<dyn std::error::Error>>;

/// Loading a small file takes much less, also on a busy computer.
const LONG: Duration = Duration::from_secs(60);

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct House {
    rooms: u32,
    height: f32,
    owner: Option<Entity>,
}

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Lamp;

#[derive(Clone, Component, Debug, PartialEq, Reflect)]
#[reflect(Component)]
#[relationship(relationship_target = Riders)]
struct RidesOn(Entity);

#[derive(Component, Debug, Default, Reflect)]
#[reflect(Component, Default)]
#[relationship_target(relationship = RidesOn)]
struct Riders(Vec<Entity>);

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Sign(String);

/// A kind of file whose plugin this game does not have.
#[derive(Asset, TypePath)]
struct NeverLoaded;

#[derive(Clone, Component, Debug, Default, Reflect)]
#[reflect(Component, Default)]
struct Picture(Handle<NeverLoaded>);

#[derive(Default, Resource)]
struct Told(Vec<Entity>);

/// Files in memory, and the way to say that one changed. The system can tell that very late when it is
/// busy, and no test here is about the system.
#[derive(Clone)]
struct Files {
    folder: Dir,
    changed: Sender<AssetSourceEvent>,
}

/// Bevy watches for changes as long as it has one of these.
struct Watching;

impl AssetWatcher for Watching {}

struct Game {
    app: App,
    files: Option<Files>,
}

impl Game {
    fn new(files: &[(&str, &str)]) -> Result<Self, Box<dyn std::error::Error>> {
        Self::with(files, |_| {})
    }

    /// Starts one that has more plugins of Bevy.
    fn with(
        files: &[(&str, &str)],
        more: impl FnOnce(&mut App),
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let folder = Dir::default();
        for (name, text) in files {
            folder.insert_asset_text(Path::new(name), text);
        }
        let (tell, told) = channel();
        let root = folder.clone();
        let source = AssetSourceBuilder::new(move || {
            let root = root.clone();
            Box::new(MemoryAssetReader { root })
        });
        let source = source.with_watcher(move |changed| {
            tell.send(changed).ok()?;
            Some(Box::new(Watching))
        });
        let mut app = App::new();
        app.register_asset_source(AssetSourceId::Default, source);
        let app = Self::start(app, AssetPlugin::default(), more);
        let changed = told.recv()?;
        let files = Some(Files { folder, changed });
        Ok(Self { app, files })
    }

    fn start(mut app: App, assets: AssetPlugin, more: impl FnOnce(&mut App)) -> App {
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                watch_for_changes_override: assets.watch_for_changes_override.or(Some(true)),
                ..assets
            },
            ScenePlugin,
            TransformPlugin,
            BsnPlugin,
        ));
        more(&mut app);
        app.register_type::<Transform>()
            .register_type::<GlobalTransform>()
            .register_type::<House>()
            .register_type::<Lamp>()
            .register_type::<Sign>()
            .register_type::<RidesOn>()
            .register_type::<Riders>()
            .init_resource::<Told>()
            .add_observer(|ready: On<'_, '_, Ready>, mut told: ResMut<'_, Told>| {
                told.0.push(ready.entity);
            });
        app.finish();
        app.cleanup();
        app
    }

    /// Loads a file and spawns it, the way a game does that has the path in a variable.
    fn spawn(&mut self, file: &str) -> Result<Entity, String> {
        let scene = self.load(file);
        let world = self.app.world_mut();
        let entity = world.spawn(ScenePatchInstance(scene)).id();
        self.until(|world| world.resource::<Told>().0.contains(&entity))?;
        Ok(entity)
    }

    fn load(&mut self, file: &str) -> Handle<ScenePatch> {
        let server = self.app.world().resource::<AssetServer>();
        server.load(file.to_owned())
    }

    fn until(&mut self, is_so: impl Fn(&mut World) -> bool) -> Result<(), String> {
        let begun = Instant::now();
        while !is_so(self.app.world_mut()) {
            if begun.elapsed() > LONG {
                return Err("it did not happen".to_owned());
            }
            self.app.update();
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    /// Writes a file again, and goes on until what the game shows is so.
    fn change(
        &mut self,
        name: &str,
        text: &str,
        is_so: impl Fn(&mut World) -> bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let files = self.files.as_ref().ok_or("files in memory")?;
        files.folder.insert_asset_text(Path::new(name), text);
        let changed = AssetSourceEvent::ModifiedAsset(name.into());
        files.changed.send_blocking(changed)?;
        Ok(self.until(is_so)?)
    }

    /// Returns why parts of a loaded file are left out.
    fn left_out(&mut self, file: &str) -> Vec<Why> {
        let notes = self.notes(file).into_iter();
        notes.map(|left_out| left_out.why).collect()
    }

    fn notes(&mut self, file: &str) -> Vec<LeftOut> {
        let file = self.load(file);
        let patches = self.app.world().resource::<Assets<ScenePatch>>();
        let scene = patches.get(&file).and_then(LoadedScene::of);
        scene.map_or_else(Vec::new, |scene| scene.left_out().to_vec())
    }

    /// Loads a file that is refused, and returns why.
    fn refused(&mut self, file: &str) -> Result<String, String> {
        let scene = self.load(file);
        self.until(|world| {
            let server = world.resource::<AssetServer>();
            let state = server.load_state(&scene);
            assert!(!state.is_loaded(), "{file} is not refused");
            state.is_failed()
        })?;
        let server = self.app.world().resource::<AssetServer>();
        Ok(format!("{:?}", server.load_state(&scene)))
    }

    fn get<C: Component + Clone>(&self, entity: Entity) -> Option<C> {
        self.app.world().get::<C>(entity).cloned()
    }

    fn children(&self, entity: Entity) -> Vec<Entity> {
        children(self.app.world(), entity)
    }

    fn named(&mut self, name: &str) -> Entity {
        named(self.app.world_mut(), name).unwrap_or(Entity::PLACEHOLDER)
    }
}

fn children(world: &World, entity: Entity) -> Vec<Entity> {
    let children = world.get::<Children>(entity);
    children.map_or_else(Vec::new, |children| children.iter().copied().collect())
}

fn named(world: &mut World, name: &str) -> Option<Entity> {
    let mut names = world.query::<(Entity, &Name)>();
    let found = names.iter(world).find(|(_, it)| it.as_str() == name);
    found.map(|(entity, _)| entity)
}

const HOUSE: &str = "wrensmith_loader::tests::House";
const LAMP: &str = "wrensmith_loader::tests::Lamp";
const RIDERS: &str = "wrensmith_loader::tests::Riders";
const PLACE: &str = "bevy_transform::components::transform::Transform";

/// Writes the long names of types into a scene.
fn scene(text: &str) -> String {
    text.replace("HOUSE", HOUSE)
        .replace("LAMP", LAMP)
        .replace("RIDERS", RIDERS)
        .replace("PLACE", PLACE)
        .replace("CHILDREN", "bevy_ecs::hierarchy::Children")
}

#[test]
fn a_scene_with_components_of_the_game_is_there_with_its_children() -> Answer {
    let text = scene(
        "#Village PLACE { translation: { x: 1.0 } } \
         CHILDREN [ #First HOUSE { rooms: 3 } CHILDREN [ #Inside LAMP ] -- #Second LAMP ]",
    );
    let text = text.replace("{ x: 1.0 }", "glam::Vec3 { x: 1.0 }");
    let mut game = Game::new(&[("village.bsn", &text)])?;
    let village = game.spawn("village.bsn")?;
    assert_eq!(game.named("Village"), village);
    let place = game.get::<Transform>(village).ok_or("a place")?;
    assert_eq!(place.translation, Vec3::new(1.0, 0.0, 0.0));
    let (first, second) = (game.named("First"), game.named("Second"));
    assert_eq!(game.children(village), [first, second]);
    let house = game.get::<House>(first).ok_or("a house")?;
    assert_eq!((house.rooms, house.owner), (3, None));
    let inside = game.named("Inside");
    assert_eq!(game.children(first), [inside]);
    assert_eq!(game.get::<Lamp>(inside), Some(Lamp));
    let told = &game.app.world().resource::<Told>().0;
    for entity in [village, first, second, inside] {
        let times = told.iter().filter(|it| **it == entity).count();
        assert_eq!(times, 1, "each thing is told once");
    }
    Ok(())
}

#[test]
fn a_game_uses_a_file_in_bsn_and_puts_more_around_it() -> Answer {
    let text = scene("#House HOUSE { rooms: 3, height: 2.0 } CHILDREN [ #Inside LAMP ]");
    let mut game = Game::new(&[("a/house.bsn", &text)])?;
    let world = game.app.world_mut();
    let entity = world
        .queue_spawn_scene(bsn! {
            :"a/house.bsn"
            #Mine
            Lamp
            Children [ #Added ]
        })
        .id();
    game.until(|world| world.resource::<Told>().0.contains(&entity))?;
    assert_eq!(game.named("Mine"), entity);
    assert_eq!(game.get::<House>(entity).ok_or("a house")?.rooms, 3);
    assert_eq!(game.get::<Lamp>(entity), Some(Lamp));
    let children = [game.named("Inside"), game.named("Added")];
    assert_eq!(game.children(entity), children);
    Ok(())
}

#[test]
fn a_part_that_the_game_does_not_know_leaves_the_rest() -> Answer {
    let text = scene(
        "#Top village::Gone { size: 3 } HOUSE { rooms: 4, height: \"high\" } \
         village::Lost [ #Lost ] CHILDREN [ #Under @village::Made LAMP ]",
    );
    let mut game = Game::new(&[("top.bsn", &text)])?;
    let top = game.spawn("top.bsn")?;
    let house = game.get::<House>(top).ok_or("a house")?;
    assert_eq!((house.rooms, house.height), (4, 0.0));
    let under = game.named("Under");
    assert_eq!(game.children(top), [under]);
    assert_eq!(game.get::<Lamp>(under), Some(Lamp));
    assert_eq!(named(game.app.world_mut(), "Lost"), None);
    Ok(())
}

#[test]
fn a_file_that_is_missing_or_wrong_does_not_stop_the_game() -> Answer {
    let mut game = Game::new(&[("wrong.bsn", "#Top (("), ("bytes.bsn", "")])?;
    let files = game.files.as_ref().ok_or("files in memory")?;
    let bytes = vec![0xFF, 0xFE];
    files.folder.insert_asset(Path::new("bytes.bsn"), bytes);
    for file in ["missing.bsn", "wrong.bsn", "bytes.bsn"] {
        let scene = game.load(file);
        let entity = game
            .app
            .world_mut()
            .spawn(ScenePatchInstance(scene.clone()))
            .id();
        game.until(|world| {
            let server = world.resource::<AssetServer>();
            matches!(server.load_state(&scene), LoadState::Failed(_))
        })?;
        assert_eq!(game.children(entity), []);
    }
    Ok(())
}

/// The server holds the loader, so a loader that held the server would keep both, with every type of the game.
#[test]
fn nothing_is_left_when_a_game_goes() -> Answer {
    let scene = scene("#Top HOUSE");
    let mut game = Game::new(&[("top.bsn", &scene)])?;
    game.spawn("top.bsn")?;
    let registry = game.app.world().resource::<AppTypeRegistry>();
    let registry = Arc::downgrade(&registry.internal);
    drop(game);
    let begun = Instant::now();
    // A thread can still be at the end of its work.
    while registry.strong_count() > 0 {
        assert!(begun.elapsed() < LONG, "something keeps the game");
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

#[test]
fn a_reference_points_to_the_thing_with_that_name() -> Answer {
    let text = scene(
        "#Top HOUSE { owner: Some(#Deep) } \
         CHILDREN [ HOUSE { owner: Some(#Top) } CHILDREN [ #Deep ] ]",
    );
    let mut game = Game::new(&[("top.bsn", &text)])?;
    let (one, two) = (game.spawn("top.bsn")?, game.spawn("top.bsn")?);
    for top in [one, two] {
        let child = *game.children(top).first().ok_or("a child")?;
        let deep = *game.children(child).first().ok_or("a deep one")?;
        assert_eq!(game.get::<House>(top).ok_or("a house")?.owner, Some(deep));
        assert_eq!(game.get::<House>(child).ok_or("a house")?.owner, Some(top));
    }
    Ok(())
}

#[test]
fn a_scene_in_a_scene_can_be_changed_where_it_is_used() -> Answer {
    let lamp =
        scene("#Lamp LAMP HOUSE { rooms: 1, height: 5.0, owner: Some(#Bulb) } CHILDREN [ #Bulb ]");
    let house = scene(":\"lamp.bsn\" #Middle HOUSE { rooms: 2 }");
    let top = scene("#Top CHILDREN [ :\"house.bsn\" #Mine CHILDREN [ #Bulb ] -- :\"lamp.bsn\" ]");
    let files = [
        ("lamp.bsn", &*lamp),
        ("house.bsn", &house),
        ("top.bsn", &top),
    ];
    let mut game = Game::new(&files)?;
    let top = game.spawn("top.bsn")?;
    let [mine, plain] = game.children(top)[..] else {
        return Err("two children".into());
    };
    assert_eq!(game.named("Mine"), mine);
    let bulbs = game.children(mine);
    let house = game.get::<House>(mine).ok_or("a house")?;
    assert_eq!((house.rooms, house.height), (2, 5.0));
    assert_eq!(
        house.owner,
        bulbs.first().copied(),
        "a file sees its own names"
    );
    assert_eq!(bulbs.len(), 2);
    assert_eq!(game.get::<House>(plain).ok_or("a house")?.rooms, 1);
    assert_eq!(game.named("Lamp"), plain);
    Ok(())
}

#[test]
fn a_missing_scene_in_a_scene_leaves_the_rest() -> Answer {
    let top = scene("#Top CHILDREN [ :\"gone.bsn\" LAMP ]");
    let mut game = Game::new(&[("top.bsn", &top)])?;
    let top = game.spawn("top.bsn")?;
    let child = *game.children(top).first().ok_or("a child")?;
    assert_eq!(game.get::<Lamp>(child), Some(Lamp));
    Ok(())
}

#[test]
fn a_relationship_of_the_game_joins_both_sides() -> Answer {
    let text = scene("#Horse RIDERS [ #Anna LAMP CHILDREN [ #Hat ] -- #Ben ]");
    let mut game = Game::new(&[("horse.bsn", &text)])?;
    let horse = game.spawn("horse.bsn")?;
    let (anna, ben) = (game.named("Anna"), game.named("Ben"));
    assert_eq!(game.get::<RidesOn>(anna), Some(RidesOn(horse)));
    assert_eq!(game.get::<RidesOn>(ben), Some(RidesOn(horse)));
    let riders = game.app.world().get::<Riders>(horse).ok_or("riders")?;
    assert_eq!(riders.0, [anna, ben]);
    assert_eq!(game.children(anna), [game.named("Hat")]);
    assert_eq!(game.children(horse), []);
    Ok(())
}

#[test]
fn several_things_at_the_top_stand_in_one_with_a_place() -> Answer {
    let mut game = Game::new(&[("flat.bsn", "#One -- #Two"), ("empty.bsn", "")])?;
    let flat = game.spawn("flat.bsn")?;
    assert_eq!(game.get::<Transform>(flat), Some(Transform::IDENTITY));
    let children = [game.named("One"), game.named("Two")];
    assert_eq!(game.children(flat), children);
    let empty = game.spawn("empty.bsn")?;
    assert_eq!(game.get::<Transform>(empty), None);
    Ok(())
}

#[test]
fn a_thing_without_a_name_and_parts_gets_no_place() -> Answer {
    let text = scene("#Top CHILDREN [ CHILDREN [ #Under PLACE ] ]");
    let mut game = Game::new(&[("top.bsn", &text)])?;
    let top = game.spawn("top.bsn")?;
    let between = *game.children(top).first().ok_or("a child")?;
    assert_eq!(game.get::<Transform>(between), None);
    Ok(())
}

/// The tests of the engine are built with the feature.
#[cfg(not(feature = "bevy_post_process"))]
#[test]
fn a_part_behind_a_feature_says_which_one_the_game_needs() -> Answer {
    let part = "bevy_post_process::effect_stack::lens_distortion::LensDistortion";
    let text = scene(&format!("#Top HOUSE {{ rooms: 3 }} {part}"));
    let mut game = Game::new(&[("top.bsn", &text)])?;
    let top = game.spawn("top.bsn")?;
    assert_eq!(game.get::<House>(top).ok_or("a house")?.rooms, 3);
    assert_eq!(
        game.left_out("top.bsn"),
        [Why::Feature("bevy_post_process")]
    );
    Ok(())
}

/// The scene of the 3D template, in a game without anything that draws.
/// A game can list a part of Bevy by itself, and then it needs no feature for it.
#[test]
fn a_part_that_the_game_lists_itself_needs_no_feature() -> Answer {
    #[derive(Clone, Component, Default, Reflect)]
    #[reflect(Component, Default)]
    #[type_path = "bevy_light::directional_light"]
    struct SunDisk {
        intensity: f32,
    }
    let sun = "#Sun bevy_light::directional_light::SunDisk { intensity: 2.0 }";
    let mut game = Game::with(&[("a.bsn", sun)], |app| {
        app.register_type::<SunDisk>();
    })?;
    let thing = game.spawn("a.bsn")?;
    let sun = game.get::<SunDisk>(thing).ok_or("a sun")?;
    assert!((sun.intensity - 2.0).abs() < f32::EPSILON);
    Ok(())
}

#[test]
fn a_game_without_pictures_has_the_places_and_the_code_of_a_scene() -> Answer {
    let text =
        include_str!("../../../wrensmith_project/templates/empty-3d/files/assets/scenes/first.bsn");
    let mut game = Game::new(&[("first.bsn", text)])?;
    let first = game.spawn("first.bsn")?;
    assert_eq!(game.children(first).len(), 4);
    let cube = game.named("Cube");
    let place = game.get::<Transform>(cube).ok_or("a place")?;
    assert_eq!(place.translation, Vec3::new(0.0, 0.5, 0.0));
    let world = game.app.world();
    let file = world.get::<ScenePatchInstance>(first).ok_or("a file")?;
    let patches = world.resource::<Assets<ScenePatch>>();
    let scene = patches.get(&file.0).and_then(LoadedScene::of);
    let scene = scene.ok_or("a scene")?;
    assert_ne!(scene.left_out().len(), 0);
    let is_no_mistake = |it: &LeftOut| it.is_part_of_bevy() || it.why == Why::NoLoader;
    assert!(scene.left_out().iter().all(is_no_mistake));
    Ok(())
}

/// All of its names point to a thing, as in `bsn!`.
#[test]
fn each_name_of_a_thing_points_to_it_and_the_last_one_shows() -> Answer {
    let text = scene("#A #B CHILDREN [ HOUSE { owner: Some(#A) } -- HOUSE { owner: Some(#B) } ]");
    let mut game = Game::new(&[("a.bsn", &text)])?;
    let top = game.spawn("a.bsn")?;
    assert_eq!(game.named("B"), top);
    for child in game.children(top) {
        assert_eq!(game.get::<House>(child).ok_or("a house")?.owner, Some(top));
    }
    assert_eq!(game.left_out("a.bsn"), []);
    Ok(())
}

/// Bevy follows a circle for ever, and a file could make one with it.
#[test]
fn what_a_thing_is_in_comes_from_a_list_only() -> Answer {
    let text = scene(
        "#Top bevy_ecs::hierarchy::ChildOf(#Inside) CHILDREN [ #Inside \
         wrensmith_loader::tests::RidesOn(#Top) bevy_ecs::hierarchy::ChildOf(#Inside) ]",
    );
    let mut game = Game::new(&[("a.bsn", &text)])?;
    game.app.register_type::<ChildOf>();
    let top = game.spawn("a.bsn")?;
    let inside = game.named("Inside");
    assert_eq!(game.children(top), [inside]);
    assert!(game.app.world().get::<ChildOf>(top).is_none());
    assert_eq!(game.get::<RidesOn>(inside), None);
    Ok(())
}

#[test]
fn a_thing_starts_from_its_first_scene() -> Answer {
    let top = scene(":\"one.bsn\" :\"two.bsn\" #Top");
    let one = scene("HOUSE { rooms: 1 }");
    let two = scene("HOUSE { rooms: 2 } LAMP");
    let files = [("a.bsn", &*top), ("one.bsn", &one), ("two.bsn", &two)];
    let mut game = Game::new(&files)?;
    let top = game.spawn("a.bsn")?;
    assert_eq!(game.get::<House>(top).ok_or("a house")?.rooms, 1);
    assert_eq!(game.get::<Lamp>(top), None);
    assert_eq!(game.left_out("a.bsn"), [Why::SecondScene]);
    Ok(())
}

/// Bevy ends the program when somebody asks for a file of a kind that nothing here loads.
#[test]
fn a_file_that_nothing_here_loads_leaves_the_rest() -> Answer {
    let mut files = Vec::new();
    for (at, file) in ["a.png", "a.bsn", "a", "a.scn.ron", "folder/a.unknown"]
        .into_iter()
        .enumerate()
    {
        let text =
            format!("#Top HOUSE {{ rooms: 3 }} wrensmith_loader::tests::Picture(\"{file}\")");
        files.push((format!("{at}.bsn"), scene(&text)));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    let mut game = Game::new(&files)?;
    game.app
        .register_type::<Picture>()
        .register_type::<Handle<NeverLoaded>>();
    for (file, _) in files {
        let top = game.spawn(file)?;
        assert_eq!(game.get::<House>(top).ok_or("a house")?.rooms, 3);
        assert_eq!(game.left_out(file), [Why::NoLoader], "{file}");
    }
    Ok(())
}
