// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lining up what is selected.

use bevy::asset::Assets;
use bevy::math::{Quat, Vec3};
use bevy::mesh::{Mesh, Mesh3d, Meshable as _};
use bevy::prelude::Sphere;
use bevy::transform::components::GlobalTransform;
use wrensmith_link::message::{
    Amount, CameraMove, FindPlaces, FoundPlaces, HandleSpace, LineUp, Position, ThingMove,
    ThingNumber, ViewSide,
};
use wrensmith_scene::ThingId;

use super::built;
use crate::questions::{find_places, move_camera};
use crate::tools::table::{Table, camera, thing};

/// Each has its place in the middle. One is a cube, Wide is two units wide and Lamp has no body.
fn table(side: ViewSide) -> Table {
    let things = [
        camera(),
        thing("One", [0.0, 0.0, 0.0], ""),
        thing("Wide", [4.0, 2.0, 1.0], ""),
        thing("Lamp", [9.0, -3.0, 6.0], ""),
    ];
    let mut table = Table::with(&things, &["One", "Wide"]);
    built(
        &mut table,
        "Wide",
        &[(Vec3::new(2.0, 1.0, 1.0), Vec3::ZERO)],
    );
    move_camera(table.app.world_mut(), &CameraMove::Side(side)).expect("a side");
    table.rest();
    table
}

/// Returns where One, Wide and Lamp stand on an axis afterwards.
fn lined_up(how: LineUp, side: ViewSide, on: Vec3) -> [f32; 3] {
    let mut table = table(side);
    let names = ["One", "Wide", "Lamp"];
    let things = names.map(|name| table.thing(name));
    let before = names.map(|name| table.place(name).translation());
    table.moves(&things, ThingMove::LineUp(how), HandleSpace::World);
    let after = names.map(|name| table.place(name).translation());
    for (before, after) in before.iter().zip(&after) {
        let way = *after - *before;
        assert!(
            (way - on.abs() * way).length() < 1e-4,
            "{how:?}: {way} is off the axis"
        );
    }
    after.map(|place| place.dot(on))
}

fn assert_near(places: [f32; 3], wanted: [f32; 3]) {
    let all = places.iter().zip(&wanted);
    assert!(
        all.clone().all(|(one, other)| (one - other).abs() < 1e-4),
        "{places:?} and not {wanted:?}"
    );
}

/// A thing without a body is a point, and a wide one counts with its edge.
#[test]
fn things_come_to_the_outermost_edge_or_to_the_middle() {
    use LineUp::{Bottom, Centre, Left, Middle, Right, Top};
    let front = |how, on| lined_up(how, ViewSide::Front, on);
    assert_near(front(Left, Vec3::X), [0.0, 0.5, -0.5]);
    assert_near(front(Right, Vec3::X), [8.5, 8.0, 9.0]);
    assert_near(front(Centre, Vec3::X), [4.25; 3]);
    assert_near(front(Top, Vec3::Y), [2.0, 2.0, 2.5]);
    assert_near(front(Bottom, Vec3::Y), [-2.5, -2.5, -3.0]);
    assert_near(front(Middle, Vec3::Y), [-0.25; 3]);
}

/// From behind, the left is on the other side. From above, what is up in the picture goes along Z.
#[test]
fn left_and_up_are_those_of_the_view() {
    let from = |how, side, on| lined_up(how, side, on);
    assert_near(from(LineUp::Left, ViewSide::Back, Vec3::X), [8.5, 8.0, 9.0]);
    assert_near(
        from(LineUp::Left, ViewSide::Right, Vec3::Z),
        [5.5, 5.5, 6.0],
    );
    assert_near(from(LineUp::Top, ViewSide::Top, Vec3::Z), [0.0, 0.0, -0.5]);
    assert_near(
        from(LineUp::Top, ViewSide::Bottom, Vec3::Z),
        [5.5, 5.5, 6.0],
    );
}

/// One ends at 0.5 and Lamp is at 9, so Wide has 3.25 at each side.
#[test]
fn the_gaps_become_equal_and_the_outer_two_stay() {
    let places = lined_up(LineUp::EvenGaps, ViewSide::Top, Vec3::X);
    assert_near(places, [0.0, 4.75, 9.0]);
}

/// In a flat scene Z says only what is in front, so it stays, however large the numbers are.
#[test]
fn the_gaps_in_a_flat_scene_leave_what_is_in_front() {
    let camera = format!(
        "bevy_camera::components::Camera2d {}",
        thing("Camera", [0.0, 0.0, 0.0], "")
    );
    let things = [
        camera,
        thing("Near", [0.0, 0.0, 900.0], ""),
        thing("Middle", [10.0, 0.0, 5.0], ""),
        thing("Far", [100.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &[]);
    table.rest();
    let all = ["Near", "Middle", "Far"].map(|name| table.thing(name));
    table.moves(
        &all,
        ThingMove::LineUp(LineUp::EvenGaps),
        HandleSpace::World,
    );
    let middle = table.place("Middle").translation();
    assert_eq!(middle, Vec3::new(50.0, 0.0, 5.0));
}

fn find(table: &mut Table, things: &[ThingId], how: LineUp) -> FoundPlaces {
    let number = |thing: &ThingId| ThingNumber(thing.number());
    let question = FindPlaces {
        scene: table.path.clone(),
        version: table.held.version,
        things: things.iter().map(number).collect(),
        by: ThingMove::LineUp(how),
        space: HandleSpace::World,
    };
    find_places(table.app.world_mut(), &question).expect("an answer")
}

const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// Returns a thing that holds these, which is turned by a quarter and twice as large.
fn holder(inside: &str) -> String {
    format!(
        "#Holder {TRANSFORM} {{ translation: glam::Vec3 {{ x: 3.0, y: 1.0, z: 0.0 }}, \
         rotation: glam::Quat {{ x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }}, \
         scale: glam::Vec3 {{ x: 2.0, y: 2.0, z: 2.0 }} }} \
         bevy_ecs::hierarchy::Children [ {inside} ]"
    )
}

/// What the person sees counts, and not the numbers inside the holder.
#[test]
fn a_thing_in_a_turned_and_larger_one_comes_to_the_line_too() {
    let things = [
        camera(),
        holder(&thing("Inner", [0.0, 0.0, 1.0], "")),
        thing("Lamp", [-4.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["Inner"]);
    table.rest();
    let before = table.place("Inner").translation();
    let both = ["Inner", "Lamp"].map(|name| table.thing(name));
    table.moves(&both, ThingMove::LineUp(LineUp::Left), HandleSpace::World);
    // The cube is two units wide there.
    let place = table.place("Inner").translation();
    let wanted = Vec3::new(-3.0, before.y, before.z);
    assert!(place.abs_diff_eq(wanted, 1e-4), "{place} and not {wanted}");
}

/// A lamp on a house makes the house wider, and goes along with it.
#[test]
fn what_is_inside_a_thing_counts_for_its_edge() {
    let things = [
        camera(),
        thing(
            "House",
            [5.0, 0.0, 0.0],
            &thing("Porch", [-3.0, 0.0, 0.0], ""),
        ),
        thing("Lamp", [0.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["House", "Porch"]);
    table.rest();
    let all = ["House", "Porch", "Lamp"].map(|name| table.thing(name));
    assert!(
        find(&mut table, &all, LineUp::EvenGaps).places.is_empty(),
        "only two of them stand apart"
    );
    table.moves(&all, ThingMove::LineUp(LineUp::Left), HandleSpace::World);
    let porch = table.place("Porch").translation().x;
    assert!((porch - 0.5).abs() < 1e-4, "{porch}");
    assert_eq!(table.inner_place("Porch").translation.x, -3.0);
}

/// Somebody who keeps the scene in Git sees only what moved.
#[test]
fn what_is_on_the_line_keeps_its_text() {
    let here = format!("#Here {TRANSFORM} {{ translation: glam::Vec3 {{ x: -2.50, y: 1e0 }} }}");
    let things = [
        camera(),
        here,
        thing("There", [3.0, 0.0, 0.0], ""),
        // Far away the steps between two numbers are larger.
        thing("Far", [5000.3, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &[]);
    table.rest();
    let all = ["Here", "There", "Far"].map(|name| table.thing(name));
    table.moves(&all, ThingMove::LineUp(LineUp::Left), HandleSpace::World);
    let text = table.text();
    assert!(text.contains("x: -2.50, y: 1e0"), "{text}");
    for how in [LineUp::Left, LineUp::Right, LineUp::Centre] {
        let found = find(&mut table, &all, how);
        assert!(found.places.is_empty(), "{how:?}: {found:?}");
    }
}

/// Bevy brings the place of a thing not through something without one.
#[test]
fn something_around_a_thing_without_a_transform_is_named() {
    let bare = thing("Inner", [0.0, 0.0, 0.0], "");
    let things = [
        camera(),
        format!("#Bare bevy_ecs::hierarchy::Children [ {bare} ]"),
        thing("Lamp", [3.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &[]);
    table.rest();
    let both = ["Inner", "Lamp"].map(|name| table.thing(name));
    let found = find(&mut table, &both, LineUp::Left);
    let bare = ThingNumber(table.thing("Bare").number());
    assert_eq!((found.without_place, found.places), (vec![bare], vec![]));
}

/// The last one that the person chose can be inside another selected one.
#[test]
fn the_turn_comes_from_the_last_one_also_when_it_is_inside_another() {
    let things = [
        camera(),
        holder(&thing("Inner", [0.0, 0.0, 1.0], "")),
        thing("Lamp", [-4.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &[]);
    turn(&mut table, "Inner");
    let wanted = table.place("Inner").rotation();
    let all = ["Holder", "Lamp", "Inner"].map(|name| table.thing(name));
    table.moves(
        &all,
        ThingMove::LineUp(LineUp::SameTurn),
        HandleSpace::World,
    );
    for name in ["Holder", "Lamp"] {
        let turn = table.place(name).rotation();
        assert!(turn.angle_between(wanted) < 1e-3, "{name}: {turn}");
    }
}

#[test]
fn two_things_have_no_gaps_to_make_equal() {
    let mut table = table(ViewSide::Front);
    let things = ["One", "Lamp"].map(|name| table.thing(name));
    let found = find(&mut table, &things, LineUp::EvenGaps);
    assert!(found.places.is_empty(), "{found:?}");
}

/// Turns a thing by an eighth around the vertical axis.
fn turn(table: &mut Table, name: &str) {
    let turn = ThingMove::Turn {
        axis: Position::new(0.0, 1.0, 0.0).expect("an axis"),
        degrees: Amount::new(45.0).expect("degrees"),
    };
    table.moves(&[table.thing(name)], turn, HandleSpace::World);
}

/// Each turns where it stands, as the last one is turned.
#[test]
fn all_get_the_turn_of_the_last_one() {
    let things = [
        camera(),
        thing("One", [1.0, 2.0, 3.0], ""),
        thing("Two", [4.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["One", "Two"]);
    turn(&mut table, "Two");
    let both = ["One", "Two"].map(|name| table.thing(name));
    table.moves(
        &both,
        ThingMove::LineUp(LineUp::SameTurn),
        HandleSpace::World,
    );
    let one = table.place("One");
    let wanted = Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
    assert!(one.rotation().angle_between(wanted) < 1e-3, "{one:?}");
    assert_eq!(one.translation(), Vec3::new(1.0, 2.0, 3.0));
}

/// The box around a turned ball is larger than the ball, and nobody sees that box.
#[test]
fn a_turned_ball_comes_to_the_line_with_its_own_edge() {
    let things = [
        camera(),
        thing("Ball", [5.0, 0.0, 0.0], ""),
        thing("Lamp", [0.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["Ball"]);
    let world = table.app.world_mut();
    let ball = world
        .resource_mut::<Assets<Mesh>>()
        .add(Sphere::new(1.0).mesh().uv(64, 32));
    let entity = table.entity(table.thing("Ball"));
    table
        .app
        .world_mut()
        .entity_mut(entity)
        .insert(Mesh3d(ball));
    move_camera(table.app.world_mut(), &CameraMove::Side(ViewSide::Front)).expect("a side");
    table.rest();
    turn(&mut table, "Ball");
    let both = ["Ball", "Lamp"].map(|name| table.thing(name));
    table.moves(&both, ThingMove::LineUp(LineUp::Left), HandleSpace::World);
    let place: GlobalTransform = table.place("Ball");
    let edge = place.translation().x - 1.0;
    assert!(edge.abs() < 0.01, "the ball ends at {edge}");
}
