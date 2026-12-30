// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small game without pictures, that spawns scene files on the ways of Bevy.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a failed assertion ends the test"
)]

use std::fs;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use async_channel::Sender;
use bevy::app::{App, TaskPoolPlugin};
use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::asset::io::{AssetSourceBuilder, AssetSourceEvent, AssetSourceId, AssetWatcher};
use bevy::asset::{AssetApp as _, AssetPlugin, AssetServer, Assets, Handle, LoadState};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::name::Name;
use bevy::ecs::observer::On;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::ResMut;
use bevy::ecs::world::World;
use bevy::math::Vec3;
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::scene::{Ready, ScenePatch, ScenePatchInstance, ScenePlugin, WorldSceneExt as _, bsn};
use bevy::transform::components::Transform;

use crate::BsnPlugin;
use crate::host::{LeftOut, LoadedScene};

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
        let app = Self::start(app, AssetPlugin::default());
        let changed = told.recv()?;
        let files = Some(Files { folder, changed });
        Ok(Self { app, files })
    }

    fn start(mut app: App, assets: AssetPlugin) -> App {
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                watch_for_changes_override: Some(true),
                ..assets
            },
            ScenePlugin,
            BsnPlugin,
        ));
        app.register_type::<Transform>()
            .register_type::<House>()
            .register_type::<Lamp>()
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
fn scenes_in_a_circle_are_refused() -> Answer {
    let files = [
        ("a.bsn", ":\"b.bsn\""),
        ("b.bsn", ":\"c.bsn\""),
        ("c.bsn", ":\"a.bsn\""),
    ];
    let mut game = Game::new(&files)?;
    let scene = game.load("a.bsn");
    game.until(|world| {
        let server = world.resource::<AssetServer>();
        matches!(server.load_state(&scene), LoadState::Failed(_))
    })?;
    let state = game
        .app
        .world()
        .resource::<AssetServer>()
        .load_state(&scene);
    assert!(format!("{state:?}").contains("Circle"), "{state:?}");
    Ok(())
}

#[test]
fn scenes_that_double_each_other_end_at_the_limit() -> Answer {
    let twice = |name: &str| scene(&format!("CHILDREN [ :\"{name}.bsn\" -- :\"{name}.bsn\" ]"));
    let mut files = vec![("0.bsn".to_owned(), "#Leaf".to_owned())];
    for at in 1..40 {
        files.push((format!("{at}.bsn"), twice(&(at - 1).to_string())));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    let mut game = Game::new(&files)?;
    let scene = game.load("39.bsn");
    game.until(|world| {
        let server = world.resource::<AssetServer>();
        matches!(server.load_state(&scene), LoadState::Failed(_))
    })?;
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

#[test]
fn a_changed_file_shows_and_the_game_keeps_what_is_its_own() -> Answer {
    let before = scene(
        "#Top HOUSE { rooms: 1 } LAMP \
         CHILDREN [ #Stays HOUSE { rooms: 1 } -- #Goes -- #Moves ]",
    );
    let after = scene(
        "#Top HOUSE { rooms: 2, owner: Some(#Comes) } \
         CHILDREN [ #Moves -- #Comes CHILDREN [ #Deep LAMP ] -- #Stays HOUSE { rooms: 1 } ]",
    );
    let mut game = Game::new(&[("top.bsn", &before)])?;
    let (one, two) = (game.spawn("top.bsn")?, game.spawn("top.bsn")?);
    let [stays, goes, moves] = game.children(one)[..] else {
        return Err("three children".into());
    };
    let world = game.app.world_mut();
    let own = world.spawn(ChildOf(one)).id();
    // The game changed what the file does not change.
    let mut house = world.get_mut::<House>(stays).ok_or("a house")?;
    house.height = 9.0;
    game.change("top.bsn", &after, |world| {
        let rooms = |entity| world.get::<House>(entity).map(|house| house.rooms);
        rooms(one) == Some(2) && rooms(two) == Some(2)
    })?;
    assert_eq!(game.get::<Lamp>(one), None);
    assert!(game.app.world().get_entity(goes).is_err());
    let children = game.children(one);
    let [first, comes, third, last] = children[..] else {
        return Err(format!("four children, and not {children:?}").into());
    };
    assert_eq!([first, third, last], [moves, stays, own]);
    assert_eq!(game.get::<House>(stays).ok_or("a house")?.height, 9.0);
    assert_eq!(game.get::<House>(one).ok_or("a house")?.owner, Some(comes));
    let deep = *game.children(comes).first().ok_or("a deep one")?;
    assert_eq!(game.get::<Lamp>(deep), Some(Lamp));
    assert_eq!(game.children(two).len(), 3);
    Ok(())
}

#[test]
fn a_changed_scene_in_a_scene_shows() -> Answer {
    let top = scene("#Top CHILDREN [ :\"house.bsn\" ]");
    let house = |rooms: u32| scene(&format!("#House HOUSE {{ rooms: {rooms} }}"));
    let mut game = Game::new(&[("top.bsn", &top), ("house.bsn", &house(1))])?;
    let _: Entity = game.spawn("top.bsn")?;
    let inside = game.named("House");
    game.change("house.bsn", &house(7), |world| {
        world
            .get::<House>(inside)
            .is_some_and(|house| house.rooms == 7)
    })
}

#[test]
fn a_mistake_in_a_changed_file_keeps_the_scene() -> Answer {
    let mut game = Game::new(&[("top.bsn", "#Top")])?;
    let top = game.spawn("top.bsn")?;
    let scene_file = game.load("top.bsn");
    game.change("top.bsn", "#Top ((", |world| {
        let server = world.resource::<AssetServer>();
        matches!(server.load_state(&scene_file), LoadState::Failed(_))
    })?;
    assert_eq!(game.named("Top"), top);
    let text = scene("#Top LAMP");
    game.change("top.bsn", &text, |world| world.get::<Lamp>(top).is_some())
}

/// The scene of the 3D template, in a game without anything that draws.
#[test]
fn a_game_without_pictures_has_the_places_and_the_code_of_a_scene() -> Answer {
    let text =
        include_str!("../../wrensmith_project/templates/empty-3d/files/assets/scenes/first.bsn");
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
    assert!(scene.left_out().iter().all(LeftOut::is_part_of_bevy));
    Ok(())
}

/// Wrensmith writes a new file and swaps it with the old one, and so do many editors. Bevy has its own
/// events for that on each system.
#[test]
fn a_file_that_is_swapped_shows() -> Answer {
    let folder = tempfile::tempdir()?;
    // The folder for temporary files is behind a link on macOS, and Bevy watches the real one.
    let folder = folder.path().canonicalize()?;
    let file = folder.join("top.bsn");
    let text = |rooms: u32| scene(&format!("#Top HOUSE {{ rooms: {rooms} }}"));
    fs::write(&file, text(1))?;
    let assets = AssetPlugin {
        file_path: folder.to_string_lossy().into_owned(),
        ..AssetPlugin::default()
    };
    let app = Game::start(App::new(), assets);
    let mut game = Game { app, files: None };
    let top = game.spawn("top.bsn")?;
    let begun = Instant::now();
    // A busy system can lose the news of one change, and somebody who works saves again.
    for rooms in 2.. {
        let new = folder.join("top.bsn.new");
        fs::write(&new, text(rooms))?;
        fs::rename(&new, &file)?;
        let saved = Instant::now();
        while saved.elapsed() < Duration::from_secs(5) {
            game.app.update();
            let house = game.get::<House>(top).ok_or("a house")?;
            if house.rooms > 1 {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if begun.elapsed() > LONG {
            break;
        }
    }
    Err("no change shows".into())
}
