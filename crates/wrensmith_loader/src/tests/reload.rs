// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stays and what changes when a file is read again.

use super::*;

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
struct Village;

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
    game.change("a.bsn", " \n", |world| {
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
