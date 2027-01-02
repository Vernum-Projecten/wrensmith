// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stays and what changes when a file is read again.

use bevy::ecs::lifecycle::Add;
use bevy::ecs::system::{Commands, Query};

use super::*;
use crate::build::FileThing;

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
    let app = Game::start(App::new(), assets, |_| {});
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
        // macOS tells about files very late when it has much to do.
        if begun.elapsed() > LONG * 4 {
            break;
        }
    }
    Err("no change shows".into())
}

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(House { rooms: 4, height: 0.0, owner: None }, Lamp)]
pub(super) struct Village;

const VILLAGE: &str = "wrensmith_loader::tests::reload::Village";

fn house(game: &mut Game, entity: Entity) -> Result<House, String> {
    game.get::<House>(entity)
        .ok_or_else(|| "a house".to_owned())
}

/// Changes the file and waits for its lamp, which the tests here use as the sign that it was read.
fn change_until_lamp(
    game: &mut Game,
    text: &str,
    entity: Entity,
) -> Result<(), Box<dyn std::error::Error>> {
    game.change("a.bsn", &scene(text), |world| {
        world.get::<Lamp>(entity).is_some()
    })
}

#[test]
fn a_part_that_points_to_a_thing_stays_while_nothing_about_it_changes() -> Answer {
    let own = "HOUSE { rooms: 1, owner: Some(#Under) }";
    let mut game = Game::new(&[("a.bsn", &scene(&format!("{own} CHILDREN [ #Under ]")))])?;
    let top = game.spawn("a.bsn")?;
    let under = game.named("Under");
    let world = game.app.world_mut();
    world.get_mut::<House>(top).ok_or("a house")?.height = 9.0;
    change_until_lamp(&mut game, &format!("{own} LAMP CHILDREN [ #Under ]"), top)?;
    assert_eq!(house(&mut game, top)?.height, 9.0);
    // Another thing has the name now, so the part has to point to that.
    let text = format!("{own} LAMP CHILDREN [ #Other -- CHILDREN [ #Under ] ]");
    game.change("a.bsn", &scene(&text), |world| {
        let owner = world.get::<House>(top).and_then(|house| house.owner);
        owner.is_some_and(|owner| owner != under)
    })?;
    let owner = house(&mut game, top)?.owner;
    assert_eq!(owner, Some(game.named("Under")));
    Ok(())
}

#[test]
fn a_part_that_goes_takes_nothing_from_the_others() -> Answer {
    let before = scene("#Top HOUSE { rooms: 1 } PLACE wrensmith_loader::tests::Sign(\"a\")");
    let mut game = Game::new(&[("a.bsn", &before)])?;
    let top = game.spawn("a.bsn")?;
    let world = game.app.world_mut();
    world.get_mut::<House>(top).ok_or("a house")?.height = 9.0;
    world
        .get_mut::<Transform>(top)
        .ok_or("a place")?
        .translation
        .x = 4.0;
    game.change("a.bsn", &scene("#Top HOUSE { rooms: 1 } PLACE"), |world| {
        world.get::<Sign>(top).is_none()
    })?;
    assert_eq!(house(&mut game, top)?.height, 9.0);
    assert_eq!(
        game.get::<Transform>(top).ok_or("a place")?.translation.x,
        4.0
    );
    Ok(())
}

/// Bevy brings what a component needs only when that comes.
#[test]
fn a_part_that_goes_and_that_another_one_needs_is_there_as_at_a_new_start() -> Answer {
    let before = scene(&format!("{VILLAGE} HOUSE {{ rooms: 1 }}"));
    let mut game = Game::new(&[("a.bsn", &before), ("new.bsn", VILLAGE)])?;
    game.app.register_type::<Village>();
    let top = game.spawn("a.bsn")?;
    assert_eq!(house(&mut game, top)?.rooms, 1);
    game.change("a.bsn", VILLAGE, |world| {
        world
            .get::<House>(top)
            .is_some_and(|house| house.rooms != 1)
    })?;
    let new = game.spawn("new.bsn")?;
    assert_eq!(house(&mut game, top)?, house(&mut game, new)?);
    assert_eq!(house(&mut game, top)?.rooms, 4);
    Ok(())
}

/// Spawns the file with Rust code around it.
fn with_code(game: &mut Game) -> Result<Entity, String> {
    let scene = bsn! { :"a.bsn" House { rooms: 9 } Sign("code") };
    let entity = game.app.world_mut().queue_spawn_scene(scene).id();
    game.until(|world| world.resource::<Told>().0.contains(&entity))?;
    Ok(entity)
}

#[test]
fn what_the_code_puts_over_a_file_stays_as_at_a_new_start() -> Answer {
    // With a child, Bevy writes what the code says before the last thing of the file is there.
    for (inside, owner) in [
        ("", ""),
        ("CHILDREN [ #In ]", ""),
        ("CHILDREN [ #In ]", ", owner: Some(#In)"),
    ] {
        let first = format!("HOUSE {{ rooms: 1{owner} }} {inside}");
        let mut game = Game::new(&[("a.bsn", &scene(&first))])?;
        let one = with_code(&mut game)?;
        assert_eq!(house(&mut game, one)?.rooms, 9, "{first}");
        // The file changes the part, gets one that the code has too, and loses both.
        for text in [
            format!("HOUSE {{ rooms: 2{owner} }} LAMP {inside}"),
            format!("HOUSE {{ rooms: 3{owner} }} wrensmith_loader::tests::Sign(\"file\") {inside}"),
            format!("LAMP {inside}"),
        ] {
            let has_lamp = text.contains("LAMP");
            game.change("a.bsn", &scene(&text), |world| {
                world.get::<Lamp>(one).is_some() == has_lamp
            })?;
            let new = with_code(&mut game)?;
            for entity in [one, new] {
                assert_eq!(house(&mut game, entity)?.rooms, 9, "{text}");
                assert_eq!(
                    game.get::<Sign>(entity),
                    Some(Sign("code".to_owned())),
                    "{text}"
                );
            }
        }
    }
    Ok(())
}

/// Many programs empty a file before they write it.
#[test]
fn a_file_that_is_empty_for_a_moment_keeps_what_it_showed() -> Answer {
    let mut game = Game::new(&[("a.bsn", "#Top"), ("b.bsn", "#Other")])?;
    let top = game.spawn("a.bsn")?;
    let own = game.app.world_mut().spawn(ChildOf(top)).id();
    let file = game.load("a.bsn");
    game.change("a.bsn", "", |world| {
        let patches = world.resource::<Assets<ScenePatch>>();
        let scene = patches.get(&file).and_then(LoadedScene::of);
        scene.is_some_and(|scene| scene.name().is_none())
    })?;
    for _ in 0..5 {
        game.app.update();
    }
    assert_eq!(game.named("Top"), top);
    change_until_lamp(&mut game, "#Top LAMP", top)?;
    assert_eq!(game.children(top), [own]);
    Ok(())
}

/// Wrensmith writes this when somebody removes everything from a scene and saves.
#[test]
fn a_scene_that_somebody_emptied_is_empty_in_the_game_too() -> Answer {
    let files = [
        (
            "top.bsn",
            "#Top HOUSE { rooms: 1 } CHILDREN [ :\"inner.bsn\" #Inner ]",
        ),
        ("inner.bsn", "LAMP"),
    ]
    .map(|(name, text)| (name, scene(text)));
    let files = [0, 1].map(|at: usize| (files[at].0, &*files[at].1));
    let mut game = Game::new(&files)?;
    let top = game.spawn("top.bsn")?;
    let inner = game.named("Inner");
    game.change("inner.bsn", "\n", |world| {
        world.get::<Lamp>(inner).is_none()
    })?;
    assert_eq!(rooms(&mut game, top)?, 1);
    game.change("top.bsn", "\n", |world| world.get::<House>(top).is_none())?;
    assert!(game.app.world().get_entity(inner).is_err());
    Ok(())
}

#[test]
fn a_scene_in_a_scene_that_was_missing_shows_when_it_comes() -> Answer {
    let top = scene("#Top CHILDREN [ :\"late.bsn\" #Under ]");
    let mut game = Game::new(&[("a.bsn", &top)])?;
    let _: Entity = game.spawn("a.bsn")?;
    let under = game.named("Under");
    for _ in 0..5 {
        game.app.update();
    }
    let files = game.files.clone().ok_or("files in memory")?;
    files
        .folder
        .insert_asset_text(Path::new("late.bsn"), &scene("LAMP"));
    let added = AssetSourceEvent::AddedAsset("late.bsn".into());
    files.changed.send_blocking(added)?;
    game.until(|world| world.get::<Lamp>(under).is_some())?;
    Ok(())
}

/// Changes the file, and waits until the thing at its top is the one of that file.
pub(super) fn save(game: &mut Game, top: Entity, text: &str) -> Answer {
    let old = Arc::clone(&game.app.world().get::<FileThing>(top).ok_or("a file")?.flat);
    game.change("a.bsn", &scene(text), |world| {
        let shown = world.get::<FileThing>(top);
        shown.is_some_and(|shown| !Arc::ptr_eq(&old, &shown.flat))
    })
}

fn rooms(game: &mut Game, thing: Entity) -> Result<u32, String> {
    Ok(house(game, thing)?.rooms)
}

/// A bullet or an enemy that moves, and somebody who changes where it starts.
#[test]
fn what_changed_in_the_file_wins_over_what_the_game_did() -> Answer {
    for inside in ["", "CHILDREN [ #In ]"] {
        let text = |rooms: u32| format!("#Top HOUSE {{ rooms: {rooms} }} {inside}");
        let mut game = Game::new(&[("a.bsn", &scene(&text(1)))])?;
        let top = game.spawn("a.bsn")?;
        for now in [2, 3, 5] {
            game.app.update();
            let world = game.app.world_mut();
            world.get_mut::<House>(top).ok_or("a house")?.rooms = 40;
            world.entity_mut(top).insert(Name::new("Other"));
            save(&mut game, top, &format!("{} LAMP", text(now)))?;
            assert_eq!(rooms(&mut game, top)?, now, "{inside}");
            let name = game.get::<Name>(top).ok_or("a name")?;
            assert_eq!(name.as_str(), "Other", "the file says nothing new about it");
        }
        save(&mut game, top, &text(5).replace("#Top", "#New"))?;
        assert_eq!(game.get::<Name>(top).ok_or("a name")?.as_str(), "New");
    }
    Ok(())
}

/// It does not matter whether the value points to a thing, or where the thing stands.
#[test]
fn a_part_that_comes_in_the_file_wins_over_the_one_of_the_game() -> Answer {
    for owner in ["", ", owner: Some(#Top)"] {
        let mut game = Game::new(&[("a.bsn", &scene("#Top CHILDREN [ #In ]"))])?;
        let top = game.spawn("a.bsn")?;
        let inside = game.named("In");
        for thing in [top, inside] {
            let own = House {
                rooms: 7,
                ..House::default()
            };
            game.app.world_mut().entity_mut(thing).insert(own);
        }
        let part = format!("HOUSE {{ rooms: 1{owner} }}");
        save(
            &mut game,
            top,
            &format!("#Top {part} CHILDREN [ #In {part} ]"),
        )?;
        assert_eq!(rooms(&mut game, top)?, 1, "{owner}");
        assert_eq!(rooms(&mut game, inside)?, 1, "{owner}");
    }
    Ok(())
}

/// A component that needs another one can bring it with a value that is not the default of its type.
#[test]
fn a_part_that_another_one_brought_takes_the_value_of_the_file() -> Answer {
    // Once the file needs it, and once the code around the file.
    for by_code in [false, true] {
        let file = if by_code { "#Top" } else { VILLAGE };
        for owner in ["", ", owner: Some(#In)"] {
            let text = |part: &str| scene(&format!("{file} {part} CHILDREN [ #In ]"));
            let mut game = Game::new(&[("a.bsn", &text(""))])?;
            game.app.register_type::<Village>();
            let spawn = |game: &mut Game| -> Result<Entity, String> {
                if !by_code {
                    return game.spawn("a.bsn");
                }
                let scene = bsn! { :"a.bsn" Village };
                let top = game.app.world_mut().queue_spawn_scene(scene).id();
                game.until(|world| world.resource::<Told>().0.contains(&top))?;
                Ok(top)
            };
            let top = spawn(&mut game)?;
            assert_eq!(rooms(&mut game, top)?, 4);
            for now in [2, 3] {
                save(
                    &mut game,
                    top,
                    &text(&format!("HOUSE {{ rooms: {now}{owner} }}")),
                )?;
                assert_eq!(rooms(&mut game, top)?, now, "{by_code} {owner}");
            }
            save(&mut game, top, &text(""))?;
            assert_eq!(rooms(&mut game, top)?, 4, "{by_code} {owner}");
        }
    }
    Ok(())
}

/// The code can say what one of its components would bring too, and then that is its word.
#[test]
fn what_the_code_says_beside_a_part_that_brings_it_stays() -> Answer {
    let mut game = Game::new(&[("a.bsn", "#Top")])?;
    game.app.register_type::<Village>();
    let scene = bsn! { :"a.bsn" #Own Village House { rooms: 9 } };
    let top = game.app.world_mut().queue_spawn_scene(scene).id();
    game.until(|world| world.resource::<Told>().0.contains(&top))?;
    save(&mut game, top, "#New HOUSE { rooms: 2 }")?;
    assert_eq!(rooms(&mut game, top)?, 9);
    assert_eq!(game.named("Own"), top);
    Ok(())
}

#[test]
fn what_a_part_brought_goes_with_it() -> Answer {
    let mut game = Game::new(&[("a.bsn", &scene(&format!("#Top {VILLAGE}")))])?;
    game.app.register_type::<Village>();
    let top = game.spawn("a.bsn")?;
    game.app
        .world_mut()
        .entity_mut(top)
        .insert(Sign("game".to_owned()));
    assert_eq!(game.get::<Lamp>(top), Some(Lamp));
    save(&mut game, top, "#Top HOUSE { rooms: 2 }")?;
    assert_eq!(game.get::<Lamp>(top), None);
    assert_eq!(rooms(&mut game, top)?, 2);
    save(
        &mut game,
        top,
        &format!("#Top HOUSE {{ rooms: 2 }} {VILLAGE}"),
    )?;
    save(&mut game, top, &format!("#Top {VILLAGE}"))?;
    assert_eq!(rooms(&mut game, top)?, 4);
    save(&mut game, top, "#Top")?;
    assert_eq!(game.get::<House>(top), None);
    assert_eq!(game.get::<Lamp>(top), None);
    assert_eq!(game.get::<Sign>(top), Some(Sign("game".to_owned())));
    Ok(())
}

/// Bevy works out no place for what stands in a thing without one.
#[test]
fn a_place_that_goes_and_comes_back_moves_what_is_in_it() -> Answer {
    let place = |x: u8| format!("PLACE {{ translation: glam::Vec3 {{ x: {x}.0 }} }}");
    let text = |first: &str| {
        let inside = format!("#Middle PLACE CHILDREN [ #In {} ]", place(1));
        format!("#Top {first} CHILDREN [ {inside} ]")
    };
    let nothing = || (String::new(), 0.0);
    let steps = [
        (place(4), 5.0),
        nothing(),
        (place(0), 1.0),
        nothing(),
        (place(2), 3.0),
    ];
    for start in 0..2 {
        let mut game = Game::new(&[("a.bsn", &scene(&text(&steps[start].0)))])?;
        let top = game.spawn("a.bsn")?;
        let inside = game.named("In");
        for (first, x) in &steps[start + 1..] {
            // Bevy worked out the places from before.
            (0..3).for_each(|_| game.app.update());
            save(&mut game, top, &text(first))?;
            game.app.update();
            let stands = game.get::<GlobalTransform>(inside).ok_or("a place")?;
            assert_eq!(stands.translation().x, *x, "{first}");
        }
    }
    Ok(())
}

/// Bevy works the place in the world out again only when the `Transform` beside it changed.
#[test]
fn a_place_in_the_world_that_the_file_changes_gives_way_to_the_transform() -> Answer {
    let text = |transform: &str, x: u8| {
        format!(
            "#Top {transform} bevy_transform::components::global_transform::GlobalTransform(
                glam::Affine3A {{ translation: glam::Vec3A {{ x: {x}.0 }} }})"
        )
    };
    let transform = "PLACE { translation: glam::Vec3 { x: 4.0 } }";
    for (transform, stands) in [(transform, [4.0, 4.0]), ("", [3.0, 5.0])] {
        let mut game = Game::new(&[("a.bsn", &scene(&text(transform, 3)))])?;
        let top = game.spawn("a.bsn")?;
        for (x, stands) in [3, 5].into_iter().zip(stands) {
            save(&mut game, top, &text(transform, x))?;
            (0..3).for_each(|_| game.app.update());
            let place = game.get::<GlobalTransform>(top).ok_or("a place")?;
            assert_eq!(place.translation().x, stands, "{transform} {x}");
        }
    }
    Ok(())
}

/// Bevy works out no place for a thing without a `Transform`, so the one that it has is from the game.
#[test]
fn a_place_that_the_game_gave_stays_until_the_file_says_another() -> Answer {
    let world_place = |x: u8| {
        format!(
            "bevy_transform::components::global_transform::GlobalTransform(
                glam::Affine3A {{ translation: glam::Vec3A {{ x: {x}.0 }} }})"
        )
    };
    let text = |rooms: u8, x: u8, more: &str| {
        let inside = format!("#In {} {more}", world_place(x));
        format!("#Top HOUSE {{ rooms: {rooms} }} CHILDREN [ {inside} ]")
    };
    let mut game = Game::new(&[("a.bsn", &scene(&text(1, 3, "")))])?;
    let top = game.spawn("a.bsn")?;
    let inside = game.named("In");
    let stands = |game: &mut Game| {
        let place = game.get::<GlobalTransform>(inside);
        place.map(|place| place.translation().x).ok_or("a place")
    };
    assert_eq!(stands(&mut game)?, 3.0);
    let by_game = GlobalTransform::from(Transform::from_xyz(9.0, 0.0, 0.0));
    game.app.world_mut().entity_mut(inside).insert(by_game);
    // Something else changes, two times, and then something else on the same thing comes and goes.
    for text in [
        text(2, 3, ""),
        text(3, 3, ""),
        text(3, 3, "HOUSE"),
        text(3, 3, ""),
    ] {
        save(&mut game, top, &text)?;
        game.app.update();
        assert_eq!(stands(&mut game)?, 9.0, "{text}");
    }
    save(&mut game, top, &text(3, 5, ""))?;
    game.app.update();
    assert_eq!(stands(&mut game)?, 5.0);
    Ok(())
}

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(House, Transform)]
struct Wall;

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(House, Transform)]
struct Roof;

const WALL: &str = "wrensmith_loader::tests::reload::Wall";
const ROOF: &str = "wrensmith_loader::tests::reload::Roof";

/// A lamp has a `Transform` that no file writes, and the game moves it.
#[test]
fn what_is_only_brought_stays_as_the_game_has_it() -> Answer {
    let steps = [
        (
            "another order",
            format!("{WALL} {ROOF}"),
            format!("{ROOF} {WALL}"),
        ),
        ("one in front", WALL.to_owned(), format!("{ROOF} {WALL}")),
        ("one behind", WALL.to_owned(), format!("{WALL} {ROOF}")),
        (
            "a scene in front",
            WALL.to_owned(),
            format!(":\"b.bsn\" {WALL}"),
        ),
        (
            "the first one goes",
            format!("{WALL} {ROOF}"),
            ROOF.to_owned(),
        ),
        ("the other one comes", WALL.to_owned(), ROOF.to_owned()),
        ("something else", WALL.to_owned(), format!("{WALL} LAMP")),
    ];
    for (what, first, then) in steps {
        for name in ["#Top", "#In"] {
            let text = |own: &str| match name {
                "#Top" => format!("#Top {own}"),
                _ => format!("#Top PLACE CHILDREN [ #In {own} CHILDREN [ #Deep PLACE ] ]"),
            };
            let mut game = Game::new(&[("a.bsn", &scene(&text(&first))), ("b.bsn", ROOF)])?;
            game.app.register_type::<Wall>().register_type::<Roof>();
            let top = game.spawn("a.bsn")?;
            let thing = game.named(name.trim_start_matches('#'));
            game.app.update();
            let mut thing_now = game.app.world_mut().entity_mut(thing);
            thing_now.get_mut::<House>().ok_or("a house")?.rooms = 77;
            thing_now
                .get_mut::<Transform>()
                .ok_or("a place")?
                .translation
                .x = 4.0;
            save(&mut game, top, &text(&then))?;
            game.app.update();
            assert_eq!(rooms(&mut game, thing)?, 77, "{what} {name}");
            let place = game.get::<Transform>(thing).ok_or("a place")?;
            assert_eq!(place.translation.x, 4.0, "{what} {name}");
            let stands = game.get::<GlobalTransform>(thing).ok_or("a place")?;
            assert_eq!(stands.translation().x, 4.0, "{what} {name}");
            if name == "#In" {
                let deep = game.named("Deep");
                let deep = game.get::<GlobalTransform>(deep).ok_or("a place")?;
                assert_eq!(deep.translation().x, 4.0, "{what}");
            }
        }
    }
    Ok(())
}

/// The two bring a house with another number of rooms, so the file says something new.
#[test]
fn another_value_that_is_brought_comes_from_the_file() -> Answer {
    let mut game = Game::new(&[("a.bsn", &scene(&format!("#Top {WALL} {VILLAGE}")))])?;
    game.app.register_type::<Village>().register_type::<Wall>();
    let top = game.spawn("a.bsn")?;
    assert_eq!(rooms(&mut game, top)?, 0);
    game.app
        .world_mut()
        .get_mut::<House>(top)
        .ok_or("a house")?
        .rooms = 77;
    save(&mut game, top, &format!("#Top {VILLAGE} {WALL}"))?;
    assert_eq!(rooms(&mut game, top)?, 4);
    Ok(())
}

/// What the game removed does not come back with a line that has another place.
#[test]
fn what_the_game_took_away_stays_away() -> Answer {
    let mut game = Game::new(&[("a.bsn", &scene(&format!("#Top {WALL} {ROOF}")))])?;
    game.app.register_type::<Wall>().register_type::<Roof>();
    let top = game.spawn("a.bsn")?;
    game.app.world_mut().entity_mut(top).remove::<House>();
    save(&mut game, top, &format!("#Top {ROOF} {WALL}"))?;
    assert_eq!(game.get::<House>(top), None);
    Ok(())
}

/// A game can do its own things as soon as a scene is ready, and Bevy gives observers no order.
#[test]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy gives an observer its values so"
)]
fn what_the_game_does_when_a_scene_is_ready_is_not_code_around_the_file() -> Answer {
    fn in_place(ready: On<'_, '_, Ready>, mut houses: Query<'_, '_, &mut House>) {
        if let Ok(mut house) = houses.get_mut(ready.entity) {
            house.rooms = 50;
        }
    }
    fn by_command(ready: On<'_, '_, Ready>, mut commands: Commands<'_, '_>) {
        commands.entity(ready.entity).insert(House {
            rooms: 50,
            ..House::default()
        });
    }
    fn when_it_comes(added: On<'_, '_, Add<Sign>>, mut houses: Query<'_, '_, &mut House>) {
        if let Ok(mut house) = houses.get_mut(added.entity) {
            house.rooms = 50;
        }
    }
    for inside in ["", "CHILDREN [ #In ]", "RIDERS [ #In ]"] {
        for way in 0..3 {
            let text = |rooms: u32| format!("#Top HOUSE {{ rooms: {rooms} }} {inside}");
            let mut game = Game::new(&[("a.bsn", &scene(&text(1)))])?;
            match way {
                0 => game.app.add_observer(in_place),
                1 => game.app.add_observer(by_command),
                _ => game.app.add_observer(when_it_comes),
            };
            let around = bsn! { :"a.bsn" Sign("code") };
            let top = game.app.world_mut().queue_spawn_scene(around).id();
            game.until(|world| world.resource::<Told>().0.contains(&top))?;
            game.app.update();
            assert_eq!(rooms(&mut game, top)?, 50, "{way} {inside}");
            save(&mut game, top, &text(2))?;
            assert_eq!(rooms(&mut game, top)?, 2, "{way} {inside}");
            assert_eq!(game.get::<Sign>(top), Some(Sign("code".to_owned())));
        }
    }
    Ok(())
}

/// The file said how the house is, and now a roof brings one. The game had no say in either.
#[test]
fn a_part_that_the_file_no_longer_writes_comes_from_what_brings_it() -> Answer {
    let mut game = Game::new(&[(
        "a.bsn",
        &scene(&format!("#Top {WALL} HOUSE {{ rooms: 2 }}")),
    )])?;
    game.app.register_type::<Wall>().register_type::<Roof>();
    let top = game.spawn("a.bsn")?;
    assert_eq!(rooms(&mut game, top)?, 2);
    save(&mut game, top, &format!("#Top {ROOF}"))?;
    assert_eq!(rooms(&mut game, top)?, 0);
    Ok(())
}
