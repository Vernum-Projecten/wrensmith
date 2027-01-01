// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a system of a game does with the things in the world, while the scene has them as they are.

use bevy::app::App;
use bevy::ecs::change_detection::Mut;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::name::Name;
use bevy::transform::components::Transform;
use proptest::prelude::{ProptestConfig, prop, proptest};
use wrensmith_scene::{Edit, Holder, Place, ThingId};

use super::super::{ShownScene, stand_again};
use super::bases::Both;
use super::{
    CHILDREN, LINK, Random, SPRITE, TRANSFORM, VISIBILITY, any_edit, app, check, check_models,
    does, entity, named, path, run, text, things, time_is_over,
};
use crate::desk::Outcome;
use crate::scene::open::show_again;
use crate::scene::{Scenes, add, opened};

/// Does what a system of a game can do to the things in the world.
fn plays(app: &mut App, random: &Random) {
    let things = things(app);
    if things.is_empty() {
        return;
    }
    let shown = app.world().resource::<ShownScene>();
    let [one, other] = [random.one, random.other].map(|at| shown.things[at.get(&things)]);
    let own = shown.parent_of(*random.one.get(&things));
    let own = own.map(|parent| shown.things[&parent]);
    let world = app.world_mut();
    let Ok(mut one) = world.get_entity_mut(one) else {
        return;
    };
    match random.kind % 4 {
        0 => one.despawn(),
        1 => {
            one.insert(Transform::from_xyz(0.0, f32::from(random.value), 0.0));
        }
        2 => {
            one.remove::<ChildOf>();
        }
        _ => {
            let id = one.id();
            let mut around = Some(other);
            while let Some(thing) = around.filter(|thing| *thing != id) {
                around = world.get::<ChildOf>(thing).map(ChildOf::parent);
            }
            // Nothing can be in itself. In its own place it would only have another order.
            let is_new = own != Some(other);
            if around.is_none() && is_new && world.get_entity(other).is_ok() {
                world.entity_mut(id).insert(ChildOf(other));
            }
        }
    }
}

/// Puts all things back, as a press on them does.
fn press_on(app: &mut App, things: &[ThingId]) {
    app.world_mut()
        .resource_scope(|world, scenes: Mut<Scenes>| {
            let opened = scenes.get(&path()).expect("an open scene");
            stand_again(world, &path(), opened.scene.document(), things);
        });
}

fn move_into(app: &mut App, thing: ThingId, owner: ThingId) {
    let holder = Holder::Thing {
        thing: owner,
        relationship: CHILDREN.to_owned(),
    };
    let edit = Edit::Move {
        things: vec![thing],
        place: Place::LastIn(holder),
    };
    assert!(run(app, edit));
}

fn three() -> App {
    let mut app = app();
    let text = format!(
        "#One {TRANSFORM}\n--\n#Two {TRANSFORM} {CHILDREN} [ #Inner {TRANSFORM} ]\n--\n\
         #Three {TRANSFORM} {CHILDREN} [ #First {TRANSFORM} -- #Last {TRANSFORM} ]"
    );
    add(app.world_mut(), opened(&path(), &text));
    app
}

#[test]
fn what_a_game_put_into_a_thing_does_not_go_with_it() {
    let mut app = three();
    let [one, two, three] = ["One", "Two", "Three"].map(|name| named(&app, name));
    let (outer, inner) = (entity(&app, one), entity(&app, two));
    app.world_mut().entity_mut(inner).insert(ChildOf(outer));
    assert!(run(&mut app, Edit::Remove { things: vec![one] }));
    assert_eq!(entity(&app, two), inner, "it was not made again");
    check(&app, &mut super::app());
    move_into(&mut app, two, three);
    check(&app, &mut super::app());
    // This one belongs into a thing that stays, and the game has something of its own around it.
    let (first, last) = (named(&app, "First"), named(&app, "Last"));
    let (outer, inner) = (entity(&app, last), entity(&app, first));
    let own = app.world_mut().spawn(ChildOf(outer)).id();
    app.world_mut().entity_mut(inner).insert(ChildOf(own));
    assert!(run(&mut app, Edit::Remove { things: vec![last] }));
    assert_eq!(entity(&app, first), inner);
    check(&app, &mut super::app());
}

#[test]
fn a_thing_that_a_game_removed_comes_back_with_the_next_edit_or_press() {
    for presses in [false, true] {
        let mut app = three();
        let [one, two, three] = ["One", "Two", "Three"].map(|name| named(&app, name));
        for thing in [two, named(&app, "First")] {
            let gone = entity(&app, thing);
            app.world_mut().entity_mut(gone).despawn();
        }
        // An edit of the others works without them.
        move_into(&mut app, one, three);
        if presses {
            let things = things(&app);
            press_on(&mut app, &things);
        } else {
            let rename = |name: &str, thing| Edit::Rename {
                thing,
                name: Some(name.to_owned()),
            };
            // What was in it went with it, and comes back with it.
            assert!(run(&mut app, rename("Other", two)));
            let first = named(&app, "First");
            assert!(run(&mut app, rename("Again", first)));
        }
        check(&app, &mut super::app());
    }
}

/// Puts a thing of the scene into another one, as a system of a game does.
fn plays_into(app: &mut App, thing: &str, owner: &str) {
    let [thing, owner] = [thing, owner].map(|name| entity(app, named(app, name)));
    app.world_mut().entity_mut(thing).insert(ChildOf(owner));
}

fn plays_away(app: &mut App, thing: &str) {
    let thing = entity(app, named(app, thing));
    app.world_mut().entity_mut(thing).despawn();
}

/// Returns the names of what a thing is in, from the inside to the outside.
fn around(app: &App, thing: &str) -> Vec<String> {
    let world = app.world();
    let mut around = Vec::new();
    let mut next = world.get::<ChildOf>(entity(app, named(app, thing)));
    while let Some(of) = next.filter(|_| around.len() < 9) {
        let name = world.get::<Name>(of.parent());
        around.push(name.map_or_else(String::new, ToString::to_string));
        next = world.get::<ChildOf>(of.parent());
    }
    around
}

/// The scene has Low in Middle, and Middle in High.
fn deep() -> App {
    let mut app = app();
    let text = format!(
        "#One {TRANSFORM}\n--\n#High {TRANSFORM} {CHILDREN} [ #Middle {TRANSFORM} {CHILDREN} [ #Low {TRANSFORM} ] ]"
    );
    add(app.world_mut(), opened(&path(), &text));
    app
}

#[test]
fn a_thing_waits_for_what_it_is_in_when_a_game_removed_that() {
    for gone in [&["Middle"][..], &["High"], &["Middle", "High"]] {
        for presses in [false, true] {
            let mut app = deep();
            plays_into(&mut app, "Low", "One");
            for name in gone {
                plays_away(&mut app, name);
            }
            let [one, low] = ["One", "Low"].map(|name| named(&app, name));
            let inner = entity(&app, low);
            assert!(run(&mut app, Edit::Remove { things: vec![one] }));
            assert_eq!(around(&app, "Low"), Vec::<String>::new());
            if presses {
                press_on(&mut app, &[low]);
            } else {
                let name = Some("Lower".to_owned());
                assert!(run(&mut app, Edit::Rename { thing: low, name }));
            }
            assert_eq!(entity(&app, low), inner, "it was there all the time");
            check(&app, &mut super::app());
        }
    }
}

#[test]
fn nothing_ends_up_in_itself_when_a_game_turned_the_order_around() {
    let mut app = deep();
    plays_into(&mut app, "High", "One");
    let [one, low] = ["One", "Low"].map(|name| named(&app, name));
    // The scene has One in Low from now on, and the world had High with Low in One.
    move_into(&mut app, one, low);
    assert_eq!(around(&app, "One"), ["Low", "Middle", "High"]);
    check(&app, &mut super::app());
}

/// The scene gives it none, so a drag has nothing to begin with.
#[test]
fn a_place_from_a_game_is_no_place_of_the_scene() {
    let mut app = app();
    add(
        app.world_mut(),
        opened(&path(), &format!("#Door {LINK}(#Door)")),
    );
    let door = named(&app, "Door");
    let place = Transform::from_xyz(0.0, 3.0, 0.0);
    let entity = entity(&app, door);
    app.world_mut().entity_mut(entity).insert(place);
    let part = format!("{VISIBILITY}::Hidden");
    let things = vec![door];
    assert!(run(&mut app, Edit::AddPart { things, part }));
    assert_eq!(app.world().resource::<ShownScene>().place_of(door), None);
    // A picture has a place, and that is not the one of the game.
    app.world_mut().entity_mut(entity).insert(place);
    let things = vec![door];
    let part = SPRITE.to_owned();
    assert!(run(&mut app, Edit::AddPart { things, part }));
    let own = Some(Transform::IDENTITY);
    assert_eq!(app.world().resource::<ShownScene>().place_of(door), own);
    check(&app, &mut self::app());
}

#[test]
fn another_scene_that_is_read_again_does_not_need_the_thing() -> Outcome {
    let nest = format!("#Nest {TRANSFORM} {CHILDREN} [ #Egg {TRANSFORM} ]");
    let mut both = Both::new(&[("a.bsn", "#Top :\"nest.bsn\""), ("nest.bsn", &nest)])?;
    let top = named(&both.view, "Top");
    let gone = entity(&both.view, top);
    both.view.world_mut().entity_mut(gone).despawn();
    show_again(both.view.world_mut(), &[top]);
    both.rest()?;
    press_on(&mut both.view, &[top]);
    both.rest()?;
    both.check()
}

fn no_rings(app: &App) {
    let shown = app.world().resource::<ShownScene>();
    let world = app.world();
    for thing in things(app) {
        let mut seen = vec![shown.things[&thing]];
        while let Some(of) = seen.last().and_then(|thing| world.get::<ChildOf>(*thing)) {
            assert!(!seen.contains(&of.parent()), "something is in itself");
            seen.push(of.parent());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// The scene has every thing all the time, whatever a game does with what stands for it.
    #[test]
    fn a_game_cannot_take_things_from_the_scene(
        steps in prop::collection::vec((any_edit(), any_edit()), 1..20)
    ) {
        if time_is_over() {
            return Ok(());
        }
        let (mut app, mut anew) = (app(), app());
        add(app.world_mut(), opened(&path(), &text()));
        for (edit, game) in &steps {
            plays(&mut app, game);
            does(&mut app, edit);
            no_rings(&app);
            app.update();
        }
        let things = things(&app);
        press_on(&mut app, &things);
        check(&app, &mut anew);
        check_models(&mut app, &mut anew);
    }
}
