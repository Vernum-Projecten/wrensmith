// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! After any change of a file, the running game has what a new start has.

use std::any::TypeId;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Once, OnceLock};

use proptest::prelude::*;

use super::reload::Village;
use super::*;
use crate::build::FileThing;
use crate::flat::FlatValue;

/// It brings a house as the type has it, and a sign. It can point to another thing.
#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(House, Sign)]
struct Needs {
    by: Option<Entity>,
}

/// It brings the same house as [`Needs`].
#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
#[require(House)]
struct Also;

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
        "wrensmith_loader::tests::reload::Village",
        "wrensmith_loader::tests::random::Needs",
        "wrensmith_loader::tests::random::Also",
        // It points to a thing, so it comes after all others.
        "wrensmith_loader::tests::random::Needs { by: Some(#A) }",
        "PLACE",
        "PLACE { translation: glam::Vec3 { x: 4.0 } }",
        "bevy_transform::components::global_transform::GlobalTransform(glam::Affine3A {
            translation: glam::Vec3A { x: 3.0 }
        })",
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
    let inside = || prop::collection::vec(thing(depth.saturating_sub(1)), 0..3);
    (own, inside(), inside())
        .prop_map(|(own, children, riders)| {
            let list = |name: &str, inside: &[String]| match inside {
                [] => String::new(),
                inside => format!(" {name} [ {} ]", inside.join(" -- ")),
            };
            let children = list("CHILDREN", &children);
            format!("{own}{children}{}", list("RIDERS", &riders))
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
    let sign = world.get::<Sign>(entity);
    let stands = world.get::<GlobalTransform>(entity);
    let needs = (
        world.get::<Village>(entity),
        world.get::<Needs>(entity).is_some(),
    );
    let line = format!(
        "{:depth$}{:?} {house:?} {owner:?} {lamp:?} {place:?} {stands:?} {sign:?} {needs:?}\n",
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
    // Bevy works out the places in the world.
    game.app.update();
    let world = game.app.world_mut();
    let count = world.query::<&FileThing>().iter(world).count();
    let mut text = String::new();
    write_down(world, entity, 0, &mut text);
    (text, count)
}

/// Changes the file, and waits until the scene is the one of that file.
fn save(game: &mut Game, top: Entity, text: &str) {
    let old = Arc::clone(&game.app.world().get::<FileThing>(top).unwrap().flat);
    let is_new = |world: &mut World| {
        let shown = world.get::<FileThing>(top);
        shown.is_some_and(|shown| !Arc::ptr_eq(&shown.flat, &old))
    };
    game.change("a.bsn", text, is_new).unwrap();
}

fn start(first: &str, with_code: bool) -> (Game, Entity) {
    let (other, several) = (scene(OTHER), scene(SEVERAL));
    let files = [
        ("a.bsn", first),
        ("other.bsn", &*other),
        ("several.bsn", &*several),
    ];
    let mut game = Game::new(&files).unwrap();
    game.app
        .register_type::<Village>()
        .register_type::<Needs>()
        .register_type::<Also>();
    if !with_code {
        let top = game.spawn("a.bsn").unwrap();
        return (game, top);
    }
    let around = bsn! { :"a.bsn" House { rooms: 9 } Sign("code") };
    let top = game.app.world_mut().queue_spawn_scene(around).id();
    let is_ready = |world: &mut World| world.resource::<Told>().0.contains(&top);
    game.until(is_ready).unwrap();
    (game, top)
}

/// Returns the things of a scene, each one before what is in it.
fn all_things(world: &World, top: Entity) -> Vec<Entity> {
    let mut found = Vec::new();
    let mut waiting = vec![top];
    while let Some(thing) = waiting.pop() {
        found.push(thing);
        let riders = world.get::<Riders>(thing).into_iter();
        waiting.extend(riders.flat_map(|riders| riders.0.iter().copied()));
        waiting.extend(children(world, thing));
    }
    found
}

/// So long the test looks for files, whatever number of cases is asked for.
///
/// At night that is 10,240 cases, and a test may take five minutes. This leaves room for making a finding
/// smaller.
const LOOKS_FOR: Duration = Duration::from_mins(2);

/// Whether the test tried for long enough. Then it says how many cases it did.
///
/// `cargo nextest` gives each test its own process.
fn time_is_over() -> bool {
    static START: OnceLock<Instant> = OnceLock::new();
    static CASES: AtomicUsize = AtomicUsize::new(0);
    static IS_TOLD: Once = Once::new();
    let is_over = START.get_or_init(Instant::now).elapsed() > LOOKS_FOR;
    if is_over {
        IS_TOLD.call_once(|| {
            let cases = CASES.load(Ordering::Relaxed);
            println!("the time was over after {cases} random cases");
        });
    } else {
        CASES.fetch_add(1, Ordering::Relaxed);
    }
    is_over
}

/// What the game gives a house, and no file.
const TOUCHED: u32 = 99;

/// What a file says about the house of a thing.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Said {
    /// It is only there when something else needs it.
    Nothing,
    Words(Vec<Arc<str>>),
    /// It points to a thing, which can be another one with the same words.
    Points,
}

fn said(world: &World, thing: Entity) -> Option<Said> {
    let shown = world.get::<FileThing>(thing)?;
    let mut parts = shown.flat.things.get(shown.at)?.components.iter();
    let Some(house) = parts.find(|part| part.kind == TypeId::of::<House>()) else {
        return Some(Said::Nothing);
    };
    if let FlatValue::Points = house.value {
        return Some(Said::Points);
    }
    Some(Said::Words(house.words().cloned().collect()))
}

/// Whether a house stays as the game has it. Nothing when both would be right.
///
/// `is_same` is whether a game that did nothing has the same house as before.
fn is_kept(before: &Said, now: &Said, is_same: bool, is_of_code: bool) -> Option<bool> {
    match (before, now) {
        (Said::Points, _) | (_, Said::Points) => None,
        _ if is_of_code => Some(true),
        (Said::Nothing, Said::Nothing) => Some(is_same),
        _ => Some(before == now),
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::with_cases(100)
    })]

    #[test]
    fn a_file_that_changes_often_shows_as_at_a_new_start(
        files in prop::collection::vec(file(), 2..5),
        with_code in any::<bool>(),
        touched in any::<u64>(),
    ) {
        if time_is_over() {
            return Ok(());
        }
        let (first, others) = files.split_first().unwrap();
        // The game does something to one of them, and nobody to its twin.
        let (mut game, top) = start(first, with_code);
        let (mut twin, twin_top) = start(first, with_code);
        for (step, file) in others.iter().enumerate() {
            let ours = all_things(game.app.world(), top);
            for (at, thing) in ours.into_iter().enumerate() {
                if touched.rotate_right(u32::try_from(at + step * 7).unwrap()) & 1 == 1
                    && let Some(mut house) = game.app.world_mut().get_mut::<House>(thing)
                {
                    house.rooms = TOUCHED;
                }
            }
            let ours = all_things(game.app.world(), top);
            let there = all_things(twin.app.world(), twin_top);
            let house = |game: &Game, thing| game.get::<House>(thing);
            let words: HashMap<Entity, Said> = ours
                .into_iter()
                .filter(|thing| house(&game, *thing).is_some_and(|house| house.rooms == TOUCHED))
                .filter_map(|thing| Some((thing, said(game.app.world(), thing)?)))
                .collect();
            let before: HashMap<Entity, Option<House>> =
                there.into_iter().map(|thing| (thing, house(&twin, thing))).collect();
            save(&mut game, top, file);
            save(&mut twin, twin_top, file);
            let (mut fresh, new) = start(file, with_code);
            prop_assert_eq!(
                show(&mut twin, twin_top), show(&mut fresh, new),
                "step {} of {:#?}", step, files
            );
            // What the game did is there only where the file says nothing new.
            let ours = all_things(game.app.world(), top);
            let theirs = all_things(twin.app.world(), twin_top);
            prop_assert_eq!(ours.len(), theirs.len());
            for (thing, their) in ours.into_iter().zip(theirs) {
                let (our, now) = (house(&game, thing), house(&twin, their));
                let rooms = |house: &Option<House>| house.as_ref().map(|house| house.rooms);
                let is_same = before.get(&their) == Some(&now);
                let kept = match (words.get(&thing), said(game.app.world(), thing)) {
                    (Some(old), Some(new)) => is_kept(old, &new, is_same, with_code && thing == top),
                    // The game did nothing to it.
                    _ => Some(false),
                };
                let is_right = match kept {
                    Some(true) => rooms(&our) == Some(TOUCHED),
                    Some(false) => rooms(&our) == rooms(&now),
                    None => rooms(&our) == Some(TOUCHED) || rooms(&our) == rooms(&now),
                };
                prop_assert!(
                    is_right,
                    "{:?} and {:?}, kept {:?}, in step {} of {:#?}", our, now, kept, step, files
                );
            }
        }
    }
}
