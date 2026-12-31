// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! After any change of a file, the running game has what a new start has.

use proptest::prelude::*;

use super::*;
use crate::build::FileThing;
use crate::reload::flat_of;

const OTHER: &str =
    "#Other HOUSE { rooms: 5, owner: Some(#Its) } CHILDREN [ #Its LAMP ] RIDERS [ #Rider ]";
const SEVERAL: &str = "PLACE -- #A LAMP";

fn thing(depth: u32) -> BoxedStrategy<String> {
    let part = prop::sample::select(vec![
        "LAMP",
        "HOUSE { rooms: 2 }",
        "HOUSE { height: 3.0 }",
        "HOUSE { owner: Some(#A) }",
        "HOUSE { rooms: 7, owner: Some(#B) }",
        "PLACE",
        "PLACE { translation: glam::Vec3 { x: 4.0 } }",
        ":\"other.bsn\"",
        ":\"several.bsn\"",
        "#A",
        "#B",
    ]);
    let own = prop::collection::vec(part, 0..4);
    // Something has to stand there.
    let own = own.prop_map(|parts| format!("{} LAMP", parts.join(" ")));
    if depth == 0 {
        return own.boxed();
    }
    let inside = prop::collection::vec(thing(depth.saturating_sub(1)), 0..4);
    (own, inside, any::<bool>())
        .prop_map(|(own, inside, are_children)| {
            let list = if are_children { "CHILDREN" } else { "RIDERS" };
            match &inside[..] {
                [] => own,
                inside => format!("{own} {list} [ {} ]", inside.join(" -- ")),
            }
        })
        .boxed()
}

fn file() -> impl Strategy<Value = String> {
    let things = prop::collection::vec(thing(2), 1..3);
    things.prop_map(|things| scene(&things.join(" -- ")))
}

/// Writes down a thing with everything that is in it.
fn write_down(world: &World, entity: Entity, depth: usize, text: &mut String) {
    let name = |entity: Entity| world.get::<Name>(entity).map(Name::as_str);
    let house = world.get::<House>(entity);
    let owner = house.and_then(|house| house.owner).map(name);
    let house = house.map(|house| (house.rooms, house.height));
    let place = world.get::<Transform>(entity);
    let lamp = world.get::<Lamp>(entity);
    let line = format!(
        "{:depth$}{:?} {house:?} {owner:?} {lamp:?} {place:?}\n",
        "",
        name(entity)
    );
    text.push_str(&line);
    let riders = world.get::<Riders>(entity);
    let riders = riders
        .into_iter()
        .flat_map(|riders| riders.0.iter().copied());
    for inside in children(world, entity).into_iter().chain(riders) {
        write_down(world, inside, depth.saturating_add(1), text);
    }
}

fn show(game: &mut Game, entity: Entity) -> (String, usize) {
    let world = game.app.world_mut();
    let count = world.query::<&FileThing>().iter(world).count();
    let mut text = String::new();
    write_down(world, entity, 0, &mut text);
    (text, count)
}

proptest! {
    #![proptest_config(ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::with_cases(100)
    })]

    #[test]
    fn a_changed_file_shows_as_at_a_new_start(before in file(), after in file()) {
        let (other, several) = (scene(OTHER), scene(SEVERAL));
        let with = |first| [("a.bsn", first), ("other.bsn", &*other), ("several.bsn", &*several)];
        let mut game = Game::new(&with(&*before)).unwrap();
        let top = game.spawn("a.bsn").unwrap();
        let old = Arc::clone(&game.app.world().get::<FileThing>(top).unwrap().flat);
        game.change("a.bsn", &after, |world| {
            let file = world.get::<ScenePatchInstance>(top).unwrap();
            let patch = world.resource::<Assets<ScenePatch>>().get(&file.0);
            let resolved = patch.and_then(|patch| patch.resolved.as_ref());
            let new = resolved.and_then(|resolved| flat_of(&resolved.scene));
            let shown = &world.get::<FileThing>(top).unwrap().flat;
            new.is_some_and(|new| !Arc::ptr_eq(new, &old) && Arc::ptr_eq(new, shown))
        }).unwrap();
        let mut fresh = Game::new(&with(&*after)).unwrap();
        let new = fresh.spawn("a.bsn").unwrap();
        prop_assert_eq!(show(&mut game, top), show(&mut fresh, new), "{} became {}", before, after);
    }
}
