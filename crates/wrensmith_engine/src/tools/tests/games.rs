// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a system of a game moves is only in the picture, and never in the places that the app writes down.

use bevy::app::Update;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::name::Name;
use bevy::ecs::query::With;
use bevy::ecs::system::Query;
use bevy::gizmos::transform_gizmo::TransformGizmoMode;
use bevy::math::{Quat, Vec2, Vec3};
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_link::message::{
    Dragged, FindPlaces, HandleSpace, HandleTool, Position, ThingMove, ThingNumber, ViewChange,
};
use wrensmith_scene::Edit;

use super::preview::{Both, both, find, into_one, places};
use super::{VIEW_RING_MAJOR, change, grey_ring};
use crate::pace::tests::round;
use crate::questions::find_places;
use crate::tools::table::to;

fn world_place(both: &mut Both, name: &str) -> Vec3 {
    let world = both.table.app.world_mut();
    let mut things = world.query::<(&Name, &GlobalTransform)>();
    let mut things = things.iter(world);
    let found = things.find(|(own, _)| own.as_str() == name);
    found.expect("a thing").1.translation()
}

/// Moves things once, as a system of a game, and puts them into something of its own.
fn moved_by_a_game(both: &mut Both, names: &[&str]) {
    let world = both.table.app.world_mut();
    let mut things = world.query::<(Entity, &Name, &mut Transform)>();
    let mut moved = Vec::new();
    for (thing, name, mut place) in things.iter_mut(world) {
        if names.contains(&name.as_str()) {
            place.translation += Vec3::new(0.0, 0.3, 0.125);
            place.rotation = Quat::from_rotation_z(0.3);
            place.scale = Vec3::splat(1.5);
            moved.push(thing);
        }
    }
    for thing in moved {
        let own = world.spawn(Transform::from_scale(Vec3::splat(2.0))).id();
        world.entity_mut(thing).insert(ChildOf(own));
    }
    round(&mut both.table.app);
}

/// The world is not where a drag begins. Otherwise the file would get what a game did before the press.
#[test]
fn what_a_game_moved_before_a_press_is_in_no_drag() {
    for tool in [HandleTool::Move, HandleTool::Turn, HandleTool::Scale] {
        for inside in [false, true] {
            let mut ends = Vec::new();
            for moved in [&[][..], &["One"], &["Two", "One"]] {
                let mut both = both();
                if inside {
                    into_one(&mut both);
                }
                let tools = [
                    ViewChange::Tool(tool),
                    ViewChange::Space(HandleSpace::Local),
                ];
                change(&mut both.table, &tools);
                both.select(&["Two"]);
                moved_by_a_game(&mut both, moved);
                // The handles stand where the scene has the thing.
                let start = if tool == HandleTool::Turn {
                    let ring = grey_ring(&mut both.table.app, TransformGizmoMode::Rotate);
                    both.table
                        .in_view(ring.transform_point(Vec3::X * VIEW_RING_MAJOR))
                } else {
                    let middle = both.table.in_view(Vec3::new(2.0, 0.0, 0.0));
                    middle + Vec2::new(50.0, 0.0)
                };
                let press = both.grab_at(start);
                both.inputs(&[to(start + Vec2::new(40.0, 40.0))]);
                both.ask(press, false, None);
                let two = both.table.inner_place("Two");
                // What does not move with it is not looked at.
                let shown = (two, inside.then(|| both.table.inner_place("One")));
                both.let_go();
                let (last, _) = places(both.ask(press, false, None));
                ends.push((last, shown));
            }
            assert_eq!(ends[0], ends[1], "{tool:?} {inside}");
            assert_eq!(ends[0], ends[2], "{tool:?} {inside}");
        }
    }
}

/// The scene still has it, and the engine must not end over it.
#[test]
fn a_press_on_a_thing_whose_parent_a_game_removed_works() {
    let mut both = both();
    into_one(&mut both);
    both.select(&["Two"]);
    let [one, two] = ["One", "Two"].map(|name| both.table.entity(both.table.thing(name)));
    let world = both.table.app.world_mut();
    let own = world.spawn(Transform::from_xyz(0.0, 2.0, 0.0)).id();
    world.entity_mut(two).insert(ChildOf(own));
    world.despawn(one);
    round(&mut both.table.app);
    let (start, press) = both.grab(Vec3::new(2.0, 0.0, 0.0));
    both.drag_on(start, 40.0);
    let (moved, _) = places(both.ask(press, false, None));
    let [_, y, z] = moved[0].translation.expect("a place");
    assert_eq!([y, z], [0.0, 0.0]);
}

/// A model takes a while to come, and it would be away for that time.
#[test]
fn a_press_makes_nothing_again() {
    let mut both = both();
    both.select(&["One"]);
    let one = both.table.entity(both.table.thing("One"));
    let part = both.table.app.world_mut().spawn(ChildOf(one)).id();
    moved_by_a_game(&mut both, &["One"]);
    let (start, press) = both.grab(Vec3::ZERO);
    both.drag_on(start, 40.0);
    both.ask(press, false, None);
    both.let_go();
    both.end(press);
    let world = both.table.app.world();
    assert_eq!(world.get::<ChildOf>(part).map(ChildOf::parent), Some(one));
    assert_eq!(
        world.get::<ChildOf>(one),
        None,
        "it is out of the game again"
    );
}

#[test]
fn an_agent_moves_a_thing_from_where_the_scene_has_it_and_not_from_where_a_game_has_it() {
    let mut both = both();
    into_one(&mut both);
    moved_by_a_game(&mut both, &["One", "Two"]);
    let version = both.version;
    // The outer one is still aside when the inner one is asked about.
    for (name, x) in [("Two", 2.0), ("One", 0.0)] {
        let found = find(&mut both, name, version).expect("places");
        assert_eq!(found[0].translation, Some([x, 3.0, 0.0]), "{name}");
    }
    let world = both.table.app.world_mut();
    let mut things = world.query::<&mut Transform>();
    for mut place in things.iter_mut(world) {
        place.rotation = Quat::from_rotation_y(0.5);
    }
    let thing = both.table.thing("Two");
    let question = FindPlaces {
        scene: both.table.path.clone(),
        version,
        things: vec![ThingNumber(thing.number())],
        by: ThingMove::Scale(Position::new(2.0, 3.0, 4.0).expect("factors")),
        space: HandleSpace::Local,
    };
    let found = find_places(both.table.app.world_mut(), &question).expect("places");
    assert_eq!(found.places[0].scale, Some([2.0, 3.0, 4.0]));
}

/// A system that moves everything in each frame.
fn game(mut things: Query<&mut Transform, With<Name>>) {
    for mut thing in &mut things {
        thing.translation += Vec3::new(0.25, 0.5, 0.0);
        thing.scale *= 1.5;
    }
}

/// The copies come a little after the press, and what they are in can have moved by then.
#[test]
fn what_a_game_moves_is_not_in_the_places_of_copies() {
    let mut ends = Vec::new();
    for has_game in [false, true] {
        let mut both = both();
        into_one(&mut both);
        both.select(&["Two"]);
        let there = world_place(&mut both, "Two");
        let (start, press) = both.grab(there);
        both.drag_on(start, 40.0);
        let Some(Dragged::Copy { .. }) = both.ask(press, true, None) else {
            panic!("a wish for copies");
        };
        if has_game {
            both.table.app.add_systems(Update, game);
            round(&mut both.table.app);
        }
        let things = vec![both.table.thing("Two")];
        let copies = both.edit(Edit::Duplicate { things }).changes.added;
        let numbers = copies.iter().map(|copy| ThingNumber(copy.number()));
        both.ask(press, true, Some(numbers.collect()));
        both.drag_on(start, 80.0);
        both.let_go();
        let (last, over) = places(both.ask(press, true, None));
        assert!(over);
        ends.push(last);
    }
    assert_eq!(ends[0], ends[1]);
}

/// The systems of a game move things in every frame. What the app writes into the file comes from the scene and from
/// the mouse alone.
#[test]
fn what_a_system_of_a_game_moves_is_not_in_the_places_of_a_drag() {
    let mut ends = Vec::new();
    for has_game in [false, true] {
        let mut both = both();
        both.select(&["One"]);
        let (start, press) = both.grab(Vec3::ZERO);
        both.drag_on(start, 40.0);
        places(both.ask(press, false, None));
        if has_game {
            both.table.app.add_systems(Update, game);
        }
        for by in [60.0, 80.0, 120.0] {
            both.drag_on(start, by);
            both.ask(press, false, None);
        }
        both.let_go();
        let (last, over) = places(both.ask(press, false, None));
        assert!(over);
        ends.push(last);
    }
    assert_eq!(ends[0], ends[1]);
}
