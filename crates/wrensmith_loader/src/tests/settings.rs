// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The values that belong to a whole scene.

use bevy::app::Update;
use bevy::ecs::reflect::ReflectResource;
use bevy::ecs::system::Res;
use bevy::time::{self, Time, TimePlugin, Virtual};

use super::*;

#[derive(Clone, Debug, Default, PartialEq, Reflect, Resource)]
#[reflect(Default, Resource)]
struct Sky {
    colour: Vec3,
    light: f32,
    clouds: Vec<f32>,
}

/// The game has none before a scene brings it.
#[derive(Clone, Debug, PartialEq, Reflect, Resource)]
#[reflect(Default, Resource)]
struct Goal {
    apples: u32,
    pears: u32,
}

impl Default for Goal {
    fn default() -> Self {
        Self {
            apples: 1,
            pears: 1,
        }
    }
}

/// It points to a thing of the scene.
#[derive(Clone, Debug, PartialEq, Reflect, Resource)]
#[reflect(Resource)]
struct Hero(Option<Entity>);

#[derive(Clone, Debug, Default, PartialEq, Reflect, Resource)]
#[reflect(Default, Resource)]
#[component(immutable)]
struct Fixed(u32);

const SKY: &str = "wrensmith_loader::tests::settings::Sky";
const GOAL: &str = "wrensmith_loader::tests::settings::Goal";

/// What `main` of the game has.
fn own() -> Sky {
    Sky {
        colour: Vec3::splat(0.5),
        light: 300.0,
        clouds: vec![1.0, 2.0],
    }
}

fn file(settings: &str) -> String {
    file_with(settings, 1)
}

fn file_with(settings: &str, rooms: u32) -> String {
    let house = scene(&format!("#House HOUSE {{ rooms: {rooms} }}"));
    format!("#Settings wrensmith_loader::SceneSettings {settings}\n--\n{house}\n")
}

fn light(value: f32) -> String {
    format!("{SKY} {{ light: {value:?} }}")
}

fn game(files: &[(&str, &str)]) -> Result<Game, Box<dyn std::error::Error>> {
    Game::with(files, |app| {
        app.add_plugins(TimePlugin)
            .insert_resource(own())
            .register_type::<Sky>()
            .register_type::<Goal>()
            .register_type::<Hero>()
            .register_type::<Fixed>()
            .register_type::<Time<time::Fixed>>()
            .register_type::<Time<Virtual>>();
    })
}

fn sky(game: &Game) -> Sky {
    game.app.world().resource::<Sky>().clone()
}

fn has_light(world: &World, light: f32) -> bool {
    world.resource::<Sky>().light.to_bits() == light.to_bits()
}

fn goal(game: &Game) -> Option<Goal> {
    game.app.world().get_resource::<Goal>().cloned()
}

/// The game itself makes it dark.
fn night(game: &mut Game) {
    game.app.world_mut().resource_mut::<Sky>().light = 0.0;
}

fn go(game: &mut Game, scene: Entity) {
    game.app.world_mut().despawn(scene);
}

#[test]
fn the_values_of_a_scene_count_while_it_is_there() -> Answer {
    let time = "bevy_time::time::Time<bevy_time::virt::Virtual> \
                { context: bevy_time::virt::Virtual { relative_speed: 2.0 } }";
    let all = format!("{} {GOAL} {{ apples: 7 }} {time}", light(20.0));
    let mut game = game(&[("a.bsn", &file(&all))])?;
    let speed = |game: &Game| {
        game.app
            .world()
            .resource::<Time<Virtual>>()
            .relative_speed()
    };
    let scene = game.spawn("a.bsn")?;
    assert_eq!(
        sky(&game),
        Sky {
            light: 20.0,
            ..own()
        }
    );
    assert_eq!(
        goal(&game),
        Some(Goal {
            apples: 7,
            pears: 1
        })
    );
    assert_eq!(speed(&game), 2.0);
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        game.app.update();
    }
    let before = game.app.world().resource::<Time<Virtual>>().elapsed();
    assert!(before > Duration::ZERO);
    go(&mut game, scene);
    assert_eq!(sky(&game), own());
    assert_eq!(goal(&game), Some(Goal::default()), "a system can need it");
    assert_eq!(speed(&game), 1.0);
    let after = game.app.world().resource::<Time<Virtual>>().elapsed();
    assert_eq!(after, before, "the time that went by is no setting");
    Ok(())
}

#[test]
fn a_change_of_the_game_goes_with_the_scene() -> Answer {
    let mut game = game(&[("a.bsn", &file(&light(20.0)))])?;
    let scene = game.spawn("a.bsn")?;
    night(&mut game);
    // No scene names this one.
    game.app.world_mut().resource_mut::<Sky>().clouds = vec![9.0];
    let wanted = Sky {
        clouds: vec![9.0],
        ..own()
    };
    go(&mut game, scene);
    assert_eq!(sky(&game), wanted);
    // Nobody can tell a value that the game sets just before from the night.
    let scene = game.spawn("a.bsn")?;
    game.app.world_mut().resource_mut::<Sky>().light = 70.0;
    go(&mut game, scene);
    assert_eq!(sky(&game), wanted);
    let scene = game.spawn("a.bsn")?;
    go(&mut game, scene);
    game.app.world_mut().resource_mut::<Sky>().light = 70.0;
    game.app.update();
    assert_eq!(sky(&game).light, 70.0);
    Ok(())
}

#[test]
fn the_last_scene_counts_and_then_the_one_before() -> Answer {
    let mut game = game(&[
        ("a.bsn", &file(&light(20.0))),
        ("b.bsn", &file(&light(30.0))),
    ])?;
    let light = |game: &Game| sky(game).light;
    let (a, b) = (game.spawn("a.bsn")?, game.spawn("b.bsn")?);
    assert_eq!(light(&game), 30.0);
    go(&mut game, b);
    assert_eq!(light(&game), 20.0);
    let b = game.spawn("b.bsn")?;
    go(&mut game, a);
    assert_eq!(light(&game), 30.0);
    go(&mut game, b);
    assert_eq!(sky(&game), own());
    let a = game.spawn("a.bsn")?;
    night(&mut game);
    let b = game.spawn("b.bsn")?;
    assert_eq!(light(&game), 30.0);
    go(&mut game, b);
    assert_eq!(light(&game), 0.0, "it was night in the first one");
    go(&mut game, a);
    assert_eq!(sky(&game), own());
    Ok(())
}

#[test]
fn each_value_of_two_scenes_counts_by_itself() -> Answer {
    let a = format!(
        "{SKY} {{ light: 20.0, colour: glam::Vec3 {{ x: 0.1, y: 0.1 }} }} {GOAL} {{ apples: 5 }}"
    );
    let b = format!("{SKY} {{ colour: glam::Vec3 {{ y: 0.2, z: 0.2 }} }} {GOAL} {{ pears: 6 }}");
    let mut game = game(&[("a.bsn", &file(&a)), ("b.bsn", &file(&b))])?;
    let both = |game: &Game| (sky(game).light, sky(game).colour);
    let (a, b) = (game.spawn("a.bsn")?, game.spawn("b.bsn")?);
    assert_eq!(both(&game), (20.0, Vec3::new(0.1, 0.2, 0.2)));
    assert_eq!(
        goal(&game),
        Some(Goal {
            apples: 5,
            pears: 6
        })
    );
    go(&mut game, a);
    assert_eq!(both(&game), (300.0, Vec3::new(0.5, 0.2, 0.2)));
    assert_eq!(
        goal(&game),
        Some(Goal {
            apples: 1,
            pears: 6
        })
    );
    let a = game.spawn("a.bsn")?;
    assert_eq!(both(&game), (20.0, Vec3::new(0.1, 0.1, 0.2)));
    go(&mut game, b);
    assert_eq!(both(&game), (20.0, Vec3::new(0.1, 0.1, 0.5)));
    go(&mut game, a);
    assert_eq!(sky(&game), own());
    assert_eq!(goal(&game), Some(Goal::default()));
    Ok(())
}

/// The next system that asks for it would stop the game.
#[test]
fn a_resource_that_the_game_sets_later_stays() -> Answer {
    let mut game = game(&[("a.bsn", &file(&format!("{GOAL} {{ apples: 7 }}")))])?;
    let scene = game.spawn("a.bsn")?;
    game.app.insert_resource(Goal {
        apples: 3,
        pears: 8,
    });
    game.app.add_systems(Update, |goal: Res<'_, Goal>| {
        assert_eq!(goal.pears, 8);
    });
    go(&mut game, scene);
    game.app.update();
    assert_eq!(
        goal(&game),
        Some(Goal {
            apples: 1,
            pears: 8
        })
    );
    Ok(())
}

/// Bevy checks both in its own functions, and a file goes past them.
#[test]
fn a_time_that_cannot_run_is_left_out() -> Answer {
    let speed = |speed: &str| {
        file(&format!(
            "bevy_time::time::Time<bevy_time::virt::Virtual> \
             {{ context: bevy_time::virt::Virtual {{ relative_speed: {speed} }} }}"
        ))
    };
    let step = |nanos: u32| {
        file(&format!(
            "bevy_time::time::Time<bevy_time::fixed::Fixed> {{ context: bevy_time::fixed::Fixed {{ \
             timestep: core::time::Duration {{ secs: 0, nanos: {nanos} }} }} }}"
        ))
    };
    let (none, short, good) = (step(0), step(1), step(4_000_000));
    let wrap = file(
        "bevy_time::time::Time<bevy_time::virt::Virtual> { \
         wrap_period: core::time::Duration { secs: 0, nanos: 0 } }",
    );
    let (back, far) = (speed("-1.0"), speed("1e300"));
    let mut game = game(&[
        ("back.bsn", &back),
        ("far.bsn", &far),
        ("step.bsn", &none),
        ("short.bsn", &short),
        ("good.bsn", &good),
        ("wrap.bsn", &wrap),
        ("a.bsn", &speed("2.0")),
    ])?;
    let now = |world: &World| world.resource::<Time<Virtual>>().relative_speed();
    for file in ["back.bsn", "far.bsn", "step.bsn", "short.bsn", "wrap.bsn"] {
        let scene = game.spawn(file)?;
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(2));
            game.app.update();
        }
        assert_eq!(now(game.app.world()), 1.0, "{file}");
        let world = game.app.world();
        let usual = Time::<time::Fixed>::default().timestep();
        assert_eq!(
            world.resource::<Time<time::Fixed>>().timestep(),
            usual,
            "{file}"
        );
        assert!(
            !world.resource::<Time<Virtual>>().wrap_period().is_zero(),
            "{file}"
        );
        go(&mut game, scene);
    }
    let scene = game.spawn("good.bsn")?;
    let step = game.app.world().resource::<Time<time::Fixed>>().timestep();
    assert_eq!(step, Duration::from_millis(4));
    go(&mut game, scene);
    let _: Entity = game.spawn("a.bsn")?;
    assert_eq!(now(game.app.world()), 2.0);
    game.change("a.bsn", &back, |world| now(world) < 2.0)?;
    assert_eq!(now(game.app.world()), 1.0);
    game.app.update();
    Ok(())
}

/// The same order as after a new start of the game.
#[test]
fn a_scene_that_gets_its_first_setting_later_keeps_its_place() -> Answer {
    let mut game = game(&[("a.bsn", &file("")), ("b.bsn", &file(&light(30.0)))])?;
    let a = game.spawn("a.bsn")?;
    let house = game.named("House");
    let b = game.spawn("b.bsn")?;
    game.change("a.bsn", &file_with(&light(40.0), 2), |world| {
        world
            .get::<House>(house)
            .is_some_and(|house| house.rooms == 2)
    })?;
    assert_eq!(sky(&game).light, 30.0);
    go(&mut game, b);
    assert_eq!(sky(&game).light, 40.0);
    go(&mut game, a);
    assert_eq!(sky(&game), own());
    Ok(())
}

#[test]
fn the_same_scene_twice_counts_until_both_are_gone() -> Answer {
    let mut game = game(&[("a.bsn", &file(&light(20.0)))])?;
    let (first, second) = (game.spawn("a.bsn")?, game.spawn("a.bsn")?);
    go(&mut game, first);
    assert_eq!(sky(&game).light, 20.0);
    go(&mut game, second);
    assert_eq!(sky(&game), own());
    Ok(())
}

#[test]
fn a_scene_that_cannot_be_read_sets_nothing() -> Answer {
    let good = file(&light(20.0));
    let mut game = game(&[("a.bsn", &format!("{good} ]"))])?;
    let why = game.refused("a.bsn")?;
    assert!(why.contains("a.bsn"), "{why}");
    for _ in 0..3 {
        game.app.update();
    }
    assert_eq!(sky(&game), own());
    Ok(())
}

#[test]
fn what_two_things_of_a_scene_say_counts_together() -> Answer {
    let mark = "wrensmith_loader::SceneSettings";
    let text = format!(
        "#One {mark} {SKY} {{ light: 20.0 }}\n--\n#Two {mark} {SKY} {{ colour: glam::Vec3 {{ x: 0.1 }} }} {GOAL} {{ pears: 4 }}\n"
    );
    let mut game = game(&[("a.bsn", &text)])?;
    let scene = game.spawn("a.bsn")?;
    assert_eq!((sky(&game).light, sky(&game).colour.x), (20.0, 0.1));
    go(&mut game, scene);
    assert_eq!(sky(&game), own());
    Ok(())
}

#[test]
fn a_saved_scene_changes_only_what_is_different_in_it() -> Answer {
    let both = |light: f32, x: f32| {
        format!("{SKY} {{ light: {light:?}, colour: glam::Vec3 {{ x: {x:?} }} }}")
    };
    let mut game = game(&[("a.bsn", &file(&both(20.0, 0.1)))])?;
    let scene = game.spawn("a.bsn")?;
    for light in [30.0, 40.0, 50.0] {
        game.change("a.bsn", &file(&both(light, 0.1)), |world| {
            has_light(world, light)
        })?;
    }
    night(&mut game);
    let house = game.named("House");
    let rooms = |world: &mut World, wanted| {
        world
            .get::<House>(house)
            .is_some_and(|house| house.rooms == wanted)
    };
    game.change("a.bsn", &file_with(&both(50.0, 0.1), 2), |world| {
        rooms(world, 2)
    })?;
    assert_eq!(
        sky(&game).light,
        0.0,
        "the person moved nothing but the house"
    );
    game.change("a.bsn", &file_with(&both(50.0, 0.9), 2), |world| {
        world.resource::<Sky>().colour == Vec3::new(0.9, 0.5, 0.5)
    })?;
    assert_eq!(sky(&game).light, 0.0, "another value of the same resource");
    game.change("a.bsn", &file(&both(60.0, 0.9)), |world| {
        has_light(world, 60.0)
    })?;
    game.change("a.bsn", &file(&light(60.0)), |world| {
        world.resource::<Sky>().colour == own().colour
    })?;
    game.change("a.bsn", &file(""), |world| {
        *world.resource::<Sky>() == own()
    })?;
    game.change("a.bsn", &file(&both(80.0, 0.8)), |world| {
        has_light(world, 80.0)
    })?;
    go(&mut game, scene);
    assert_eq!(sky(&game), own());
    Ok(())
}

/// It shows when the other scene goes.
#[test]
fn a_saved_scene_waits_while_a_later_one_names_the_value() -> Answer {
    let mut game = game(&[
        ("a.bsn", &file(&light(20.0))),
        ("b.bsn", &file(&light(30.0))),
    ])?;
    let a = game.spawn("a.bsn")?;
    let house = game.named("House");
    let b = game.spawn("b.bsn")?;
    game.change("a.bsn", &file_with(&light(40.0), 2), |world| {
        world
            .get::<House>(house)
            .is_some_and(|house| house.rooms == 2)
    })?;
    assert_eq!(sky(&game).light, 30.0);
    go(&mut game, b);
    assert_eq!(sky(&game).light, 40.0);
    go(&mut game, a);
    assert_eq!(sky(&game), own());
    Ok(())
}

#[test]
fn settings_of_a_scene_inside_another_one_do_not_count() -> Answer {
    let inner = file(&light(20.0));
    let mut game = game(&[
        ("outer.bsn", "#Out\n--\n#In :\"a.bsn\"\n"),
        ("a.bsn", &inner),
    ])?;
    let outer = game.spawn("outer.bsn")?;
    assert_eq!(sky(&game), own());
    let notes = game.notes("outer.bsn");
    let [note] = &notes[..] else {
        return Err(format!("one note, and not {notes:?}").into());
    };
    assert_eq!((&*note.what, &note.why), (SKY, &Why::InsideAnotherScene));
    assert_eq!((note.file.to_string(), note.line), ("a.bsn".into(), 1));
    let inside = game.named("House");
    game.change("a.bsn", &file_with(&light(40.0), 2), |world| {
        world
            .get::<House>(inside)
            .is_some_and(|house| house.rooms == 2)
    })?;
    assert_eq!(sky(&game), own());
    let itself = game.spawn("a.bsn")?;
    assert_eq!(sky(&game).light, 40.0);
    assert_eq!(game.left_out("a.bsn"), []);
    go(&mut game, outer);
    assert_eq!(sky(&game).light, 40.0);
    go(&mut game, itself);
    Ok(())
}

#[test]
fn a_resource_without_the_mark_is_left_out() -> Answer {
    let text = format!("#Settings {}", light(20.0));
    let mut game = game(&[("a.bsn", &text)])?;
    let _: Entity = game.spawn("a.bsn")?;
    assert_eq!(sky(&game), own());
    assert_eq!(game.left_out("a.bsn"), [Why::OfTheGame]);
    Ok(())
}

#[test]
fn a_setting_can_point_to_a_thing_and_an_immutable_one_stays_out() -> Answer {
    let all = "wrensmith_loader::tests::settings::Hero(Some(#House)) \
               wrensmith_loader::tests::settings::Fixed(3)";
    let mut game = game(&[("a.bsn", &file(all))])?;
    game.app.insert_resource(Fixed(1));
    let scene = game.spawn("a.bsn")?;
    let house = game.named("House");
    let hero = game.app.world().get_resource::<Hero>();
    assert_eq!(hero, Some(&Hero(Some(house))));
    assert_eq!(game.app.world().resource::<Fixed>(), &Fixed(1));
    go(&mut game, scene);
    assert!(game.app.world().get_resource::<Hero>().is_some());
    Ok(())
}

/// Why the library does not leave this to Bevy.
#[test]
fn bevy_takes_a_second_resource_away() -> Answer {
    let mut game = game(&[])?;
    let second = game.app.world_mut().spawn(Sky::default()).id();
    game.app.update();
    assert_eq!(game.get::<Sky>(second), None);
    assert_eq!(sky(&game), own());
    Ok(())
}
