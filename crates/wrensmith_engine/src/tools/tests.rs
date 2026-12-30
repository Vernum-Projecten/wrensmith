// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::math::{Quat, Vec2, Vec3};
use wrensmith_link::message::{
    Amount, Button, HandleSpace, HandleTool, Key, MoveThings, NamedKey, Position, SceneAuthor,
    SnapSteps, ThingMove, ThingNumber, ViewChange,
};
use wrensmith_scene::OpenScene;

use super::table::{Table, button, camera, key, shift, thing, to};
use crate::questions::{change_view, move_things};
use crate::scene::{self, Scenes, split_done};

/// Two cubes, and one inside a thing that is turned and moved.
fn table() -> Table {
    let turned = "bevy_transform::components::transform::Transform { rotation: glam::Quat {                   x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }, translation: glam::Vec3 {                   x: 0.0, y: -2.0, z: 0.0 } }";
    let inner = thing("Inner", [0.0, 0.0, 2.0], "");
    let holder = format!("#Holder {turned} bevy_ecs::hierarchy::Children [ {inner} ]");
    let things = [
        camera(),
        thing("One", [0.0; 3], ""),
        thing("Two", [2.0, 0.0, 0.0], ""),
        holder,
    ];
    Table::with(&things, &["One", "Two", "Inner"])
}

fn change(table: &mut Table, changes: &[ViewChange]) {
    change_view(table.app.world_mut(), changes).expect("it changes");
    table.rounds(3);
}

/// Drags the handle of an axis by so many units of the scene.
fn pull(table: &mut Table, middle: Vec3, axis: Vec3, by: f32) {
    let at = table.in_view(middle);
    let along = (table.in_view(middle + axis * 0.1) - at).normalize();
    let start = at + along * 50.0;
    let unit = (table.in_view(middle + axis * 0.01) - at).length() * 100.0;
    let end = start + along * unit * by;
    table.drag(Button::Left, &[start, start.midpoint(end), end]);
}

fn undo(table: &mut Table) {
    let path = table.path.clone();
    let done = scene::edit(table.app.world_mut(), &path, |opened| {
        let done = OpenScene::undo(&mut opened.scene)?;
        let (_, changes) = split_done(done.unwrap_or_default());
        Ok::<_, wrensmith_scene::Broken>(((), changes))
    });
    assert!(matches!(done, Some(Ok(()))));
    table.rounds(2);
}

fn near(one: Vec3, other: Vec3, by: f32) -> bool {
    one.abs_diff_eq(other, by)
}

#[test]
fn a_drag_of_a_handle_is_one_step_of_undo() {
    let mut table = table();
    change(&mut table, &[ViewChange::Tool(HandleTool::Move)]);
    table.select(&["One"]);
    let before = table.text();
    pull(&mut table, Vec3::ZERO, Vec3::X, 1.0);
    let place = table.place("One").translation();
    assert!(near(place, Vec3::X, 0.05), "{place}");
    assert_eq!(table.selected(), ["One"], "the handle is no click");
    assert_eq!(table.steps(), 1);
    table.rest();
    undo(&mut table);
    assert_eq!(table.text(), before);
    assert!(near(table.place("One").translation(), Vec3::ZERO, 1e-6));
}

#[test]
fn escape_takes_a_drag_back() {
    let mut table = table();
    change(&mut table, &[ViewChange::Tool(HandleTool::Move)]);
    table.select(&["One"]);
    let before = table.text();
    let start = table.in_view(Vec3::ZERO) + Vec2::new(50.0, 0.0);
    table.hear(&[to(start)]);
    table.rounds(1);
    table.hear(&[button(Button::Left, true)]);
    table.hear(&[to(start + Vec2::new(80.0, 0.0))]);
    assert_ne!(table.text(), before);
    table.hear(&[key(Key::Named(NamedKey::Escape), true)]);
    assert_eq!(table.text(), before);
    table.hear(&[to(start + Vec2::new(120.0, 0.0))]);
    table.hear(&[button(Button::Left, false)]);
    assert_eq!(table.text(), before, "the button was still down");
    table.rest();
}

#[test]
fn the_handles_move_in_steps() {
    let mut table = table();
    let steps = SnapSteps::default();
    change(
        &mut table,
        &[
            ViewChange::Tool(HandleTool::Move),
            ViewChange::Snaps(true),
            ViewChange::Steps(steps),
        ],
    );
    table.select(&["One"]);
    pull(&mut table, Vec3::ZERO, Vec3::X, 1.1);
    assert_eq!(table.inner_place("One").translation, Vec3::X);
    let nothing = SnapSteps {
        distance: Amount::default(),
        ..steps
    };
    let refused = change_view(table.app.world_mut(), &[ViewChange::Steps(nothing)]);
    assert!(refused.is_err());
}

#[test]
fn shift_moves_a_copy() {
    let mut table = table();
    change(&mut table, &[ViewChange::Tool(HandleTool::Move)]);
    table.select(&["One"]);
    let before = table.text();
    table.hear(&[shift(true)]);
    let handle = table.in_view(Vec3::ZERO) + Vec2::new(50.0, 0.0);
    table.drag(Button::Left, &[handle]);
    assert_eq!(table.text(), before, "nobody sees a copy at the same place");
    pull(&mut table, Vec3::ZERO, Vec3::X, -1.0);
    table.hear(&[shift(false)]);
    assert!(near(table.place("One").translation(), Vec3::ZERO, 1e-6));
    let selected = table.selected();
    let [copy] = selected.as_slice() else {
        panic!("{selected:?}");
    };
    assert_ne!(copy, "One");
    let place = table.place(copy).translation();
    assert!(near(place, Vec3::NEG_X, 0.05), "{place}");
    assert_eq!(table.steps(), 1, "the copy and its way are one step");
    undo(&mut table);
    assert_eq!(table.text(), before);
}

#[test]
fn several_things_turn_around_their_middle() {
    let mut table = table();
    let (one, two) = (table.thing("One"), table.thing("Two"));
    let things = [one, two].map(|thing| ThingNumber(thing.number())).to_vec();
    let up = Position::new(0.0, 1.0, 0.0).expect("an axis");
    let question = MoveThings {
        scene: table.path.clone(),
        things,
        by: ThingMove::Turn {
            axis: up,
            degrees: Amount::new(90.0).expect("a number"),
        },
        space: HandleSpace::World,
        author: SceneAuthor::Person,
    };
    move_things(table.app.world_mut(), &question).expect("they turn");
    table.rounds(2);
    let place = table.place("One").translation();
    assert!(near(place, Vec3::new(1.0, 0.0, 1.0), 1e-4), "{place}");
    let place = table.place("Two").translation();
    assert!(near(place, Vec3::new(1.0, 0.0, -1.0), 1e-4), "{place}");
    let turn = table.inner_place("Two").rotation;
    let wanted = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    assert!(turn.angle_between(wanted) < 1e-3, "{turn}");
    assert_eq!(table.steps(), 1);
}

#[test]
fn something_inside_a_turned_thing_goes_where_the_handle_goes() {
    let mut table = table();
    change(&mut table, &[ViewChange::Tool(HandleTool::Move)]);
    // Around the vertical axis by a quarter, so 2 metres ahead are 2 metres to the right.
    let start = Vec3::new(2.0, -2.0, 0.0);
    assert!(near(table.place("Inner").translation(), start, 1e-4));
    table.select(&["Inner"]);
    pull(&mut table, start, Vec3::Y, 0.5);
    let place = table.place("Inner").translation();
    assert!(near(place, start + Vec3::Y * 0.5, 0.05), "{place}");
    let inner = table.inner_place("Inner").translation;
    assert!(near(inner, Vec3::new(0.0, 0.5, 2.0), 0.05), "{inner}");
}

#[test]
fn what_is_inside_another_selected_thing_moves_once() {
    let mut table = table();
    let things = ["Holder", "Inner"].map(|name| ThingNumber(table.thing(name).number()));
    let before = table.place("Inner").translation();
    let question = MoveThings {
        scene: table.path.clone(),
        things: things.to_vec(),
        by: ThingMove::Move(Position::new(1.0, 0.0, 0.0).expect("a way")),
        space: HandleSpace::World,
        author: SceneAuthor::Person,
    };
    move_things(table.app.world_mut(), &question).expect("they move");
    table.rounds(2);
    let after = table.place("Inner").translation();
    assert!(near(after, before + Vec3::X, 1e-4), "{before} {after}");
}

#[test]
fn everything_at_once_moves() {
    let mut table = table();
    let path = table.path.clone();
    let document = table.app.world().resource::<Scenes>().get(&path);
    let all = document.expect("a scene").scene.document().all_things();
    // One of them is the list of the scene, which has no place.
    assert!(all.len() > 5, "{all:?}");
    let before = ["One", "Inner"].map(|name| table.place(name).translation());
    let question = MoveThings {
        scene: path,
        things: all
            .iter()
            .map(|thing| ThingNumber(thing.number()))
            .collect(),
        by: ThingMove::Move(Position::new(0.0, 1.0, 0.0).expect("a way")),
        space: HandleSpace::World,
        author: SceneAuthor::Person,
    };
    move_things(table.app.world_mut(), &question).expect("they move");
    table.rounds(2);
    let after = ["One", "Inner"].map(|name| table.place(name).translation());
    for (before, after) in before.into_iter().zip(after) {
        assert!(near(after, before + Vec3::Y, 1e-4), "{before} {after}");
    }
}

#[test]
fn scaling_keeps_the_rest_of_the_place() {
    let mut table = table();
    change(&mut table, &[ViewChange::Tool(HandleTool::Scale)]);
    table.select(&["Two"]);
    let middle = Vec3::new(2.0, 0.0, 0.0);
    pull(&mut table, middle, Vec3::X, 0.5);
    let place = table.inner_place("Two");
    assert!(place.scale.x > 1.1, "{place:?}");
    assert_eq!((place.scale.y, place.scale.z), (1.0, 1.0));
    assert_eq!(place.translation, middle);
}
