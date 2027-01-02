// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Values that Bevy cannot copy or compare, and what hooks of a game write, when a file is read again.

use std::collections::HashMap;

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;

use super::reload::save;
use super::*;

/// It has no `Clone` for the types of Bevy, so nobody can copy a value with it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(opaque)]
#[reflect(Default)]
struct Closed(u32);

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
enum Tool {
    #[default]
    Nothing,
    Lent,
    Held(Closed),
}

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(Tool)]
struct Smith;

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(Tool)]
struct Mason;

/// It can hold what nobody can copy, and it brings a house.
#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(House)]
struct Owner(Tool);

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(House)]
struct Guest;

fn name(kind: &str) -> String {
    format!("wrensmith_loader::tests::values::{kind}")
}

fn game(file: &str) -> Result<Game, Box<dyn std::error::Error>> {
    let mut game = Game::new(&[("a.bsn", file)])?;
    game.app
        .register_type::<Tool>()
        .register_type::<Smith>()
        .register_type::<Mason>()
        .register_type::<Owner>()
        .register_type::<Guest>()
        .register_type::<Sets>()
        .register_type::<Orders>()
        .register_type::<Way>();
    Ok(game)
}

const HELD: Tool = Tool::Held(Closed(77));

#[test]
fn what_cannot_be_copied_stays_when_lines_swap() -> Answer {
    let (smith, mason) = (name("Smith"), name("Mason"));
    let mut game = game(&format!("#Top {smith} {mason}"))?;
    let top = game.spawn("a.bsn")?;
    *game.app.world_mut().get_mut(top).ok_or("a tool")? = HELD;
    save(&mut game, top, &format!("#Top {mason} {smith}"))?;
    assert_eq!(game.get::<Tool>(top), Some(HELD));
    save(&mut game, top, &format!("#Top {mason}"))?;
    assert_eq!(game.get::<Tool>(top), Some(HELD));
    // With the last one that needs it, it goes.
    save(&mut game, top, "#Top")?;
    assert_eq!(game.get::<Tool>(top), None);
    Ok(())
}

/// Bevy could not give the house back, because it cannot put its owner on the thing once more.
#[test]
fn what_an_owner_that_cannot_be_copied_brings_stays() -> Answer {
    let (owner, guest) = (name("Owner"), name("Guest"));
    let mut game = game(&format!("#Top {guest} {owner}"))?;
    let top = game.spawn("a.bsn")?;
    game.app
        .world_mut()
        .get_mut::<Owner>(top)
        .ok_or("an owner")?
        .0 = HELD;
    save(&mut game, top, &format!("#Top {owner} {guest}"))?;
    assert!(game.get::<House>(top).is_some());
    Ok(())
}

/// To ask whether the code said something about the tool, it would have to come off the thing.
#[test]
fn what_cannot_be_copied_stays_beside_code_around_a_file() -> Answer {
    let mut game = game("#Top")?;
    let scene = bsn! { :"a.bsn" Smith };
    let top = game.app.world_mut().queue_spawn_scene(scene).id();
    game.until(|world| world.resource::<Told>().0.contains(&top))?;
    *game.app.world_mut().get_mut(top).ok_or("a tool")? = HELD;
    let tool = name("Tool");
    save(&mut game, top, &format!("#Top {tool}::Nothing"))?;
    assert_eq!(game.get::<Tool>(top), Some(HELD));
    // The next change of the file asks again, and nobody took the tool for the word of the code.
    *game.app.world_mut().get_mut(top).ok_or("a tool")? = Tool::Nothing;
    save(&mut game, top, &format!("#Top {tool}::Lent"))?;
    assert_eq!(game.get::<Tool>(top), Some(Tool::Lent));
    Ok(())
}

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[component(on_add = set)]
struct Sets;

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[component(on_add = order)]
struct Orders;

fn set(mut world: DeferredWorld<'_>, about: HookContext) {
    if let Some(mut house) = world.get_mut::<House>(about.entity) {
        house.rooms = 50;
    }
}

fn order(mut world: DeferredWorld<'_>, about: HookContext) {
    let house = House {
        rooms: 50,
        ..House::default()
    };
    world.commands().entity(about.entity).insert(house);
}

#[test]
fn what_a_hook_of_the_game_writes_is_not_code_around_the_file() -> Answer {
    for inside in ["", "CHILDREN [ #In ]"] {
        for way in ["Sets", "Orders"] {
            for is_code in [false, true] {
                let own = if is_code { String::new() } else { name(way) };
                let text =
                    |rooms: u32| scene(&format!("#Top HOUSE {{ rooms: {rooms} }} {own} {inside}"));
                let mut game = game(&text(1))?;
                let world = game.app.world_mut();
                let top = match (is_code, way) {
                    (true, "Sets") => world.queue_spawn_scene(bsn! { :"a.bsn" Sets }).id(),
                    (true, _) => world.queue_spawn_scene(bsn! { :"a.bsn" Orders }).id(),
                    (false, _) => world.queue_spawn_scene(bsn! { :"a.bsn" }).id(),
                };
                game.until(|world| world.resource::<Told>().0.contains(&top))?;
                game.app.update();
                let what = format!("{way} {is_code} {inside}");
                let rooms = |game: &Game| game.get::<House>(top).map(|house| house.rooms);
                assert_eq!(rooms(&game), Some(50), "{what}");
                save(&mut game, top, &text(2))?;
                assert_eq!(rooms(&game), Some(2), "{what}");
            }
        }
    }
    Ok(())
}

/// Bevy makes them in one go, and only one has a word of the code about its house.
#[test]
fn many_scenes_of_one_file_keep_their_code_apart() -> Answer {
    for inside in ["", "CHILDREN [ #In ]"] {
        let text = |rooms: u32| scene(&format!("HOUSE {{ rooms: {rooms} }} {inside}"));
        let mut game = game(&text(1))?;
        let world = game.app.world_mut();
        let alone = world.queue_spawn_scene(bsn! { :"a.bsn" }).id();
        let other = world.queue_spawn_scene(bsn! { :"a.bsn" }).id();
        let nested = bsn! { :"a.bsn" Children [ :"a.bsn" Lamp -- :"a.bsn" House { rooms: 9 } ] };
        let nested = world.queue_spawn_scene(nested).id();
        game.until(|world| {
            let told = &world.resource::<Told>().0;
            [alone, other, nested].iter().all(|it| told.contains(it))
        })?;
        game.app.update();
        let rooms = |game: &mut Game| {
            let world = game.app.world_mut();
            let mut houses = world.query::<&House>();
            let mut rooms: Vec<u32> = houses.iter(world).map(|house| house.rooms).collect();
            rooms.sort_unstable();
            rooms
        };
        assert_eq!(rooms(&mut game), [1, 1, 1, 1, 9], "{inside}");
        save(&mut game, alone, &text(2))?;
        game.app.update();
        assert_eq!(rooms(&mut game), [2, 2, 2, 2, 9], "{inside}");
    }
    Ok(())
}

/// Where something walks, and the things that it passes.
#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Way {
    points: Vec<f32>,
    passes: Vec<Entity>,
    waits: HashMap<Entity, u8>,
}

/// Bevy keeps the last rows when it puts a shorter list over a longer one.
#[test]
fn a_list_that_gets_shorter_in_the_file_is_shorter_in_the_game() -> Answer {
    const LIST: &str = "wrensmith_loader::List";
    const PAIR: &str = "wrensmith_loader::Pair";
    let way = name("Way");
    let walker = format!(
        "#Walker {way} {{ points: {LIST}(1, 2, 3), passes: {LIST}(#Bridge, #Well), \
                 waits: {LIST}({PAIR}(#Bridge, 1), {PAIR}(#Well, 2)) }}"
    );
    let text = |walker: &str| {
        format!(
            "#Top {} [ {walker} -- #Bridge -- #Well ]",
            Children::type_path()
        )
    };
    let mut game = game(&text(&walker))?;
    let top = game.spawn("a.bsn")?;
    let [walker, bridge, well] = game.children(top)[..] else {
        return Err("three things".into());
    };
    let now = game.get::<Way>(walker).ok_or("a way")?;
    assert_eq!(
        (now.points, now.passes),
        (vec![1.0, 2.0, 3.0], vec![bridge, well])
    );
    assert_eq!(now.waits, HashMap::from([(bridge, 1), (well, 2)]));
    assert_eq!(game.notes("a.bsn"), []);
    let shorter = format!("#Walker {way} {{ points: {LIST}(4), passes: {LIST}(#Well) }}");
    save(&mut game, top, &text(&shorter))?;
    let now = game.get::<Way>(walker).ok_or("a way")?;
    assert_eq!((now.points, now.passes), (vec![4.0], vec![well]));
    Ok(())
}
