// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where something new comes after a click in the view.

use bevy::math::{Vec2, Vec3};
use wrensmith_link::message::{CameraMove, CameraStand, Position, ViewSide};

use super::{built, near};
use crate::questions::move_camera;
use crate::tools::place_after_click;
use crate::tools::table::{Table, camera, thing};

fn stand(table: &mut Table, at: [f32; 3], target: [f32; 3]) {
    let [at, target] = [at, target].map(|[x, y, z]| Position::new(x, y, z).expect("a place"));
    let stand = CameraStand { at, target };
    move_camera(table.app.world_mut(), &CameraMove::Stand(stand)).expect("it moves");
    table.rest();
}

/// Clicks where the view shows this place.
fn click(table: &mut Table, on: [f32; 3]) -> Option<Vec3> {
    let at = table.in_view(on.into());
    place_after_click(table.app.world_mut(), at)
}

fn comes(table: &mut Table, on: [f32; 3], wanted: [f32; 3]) {
    let found = click(table, on).expect("it is there");
    assert!(near(found, wanted.into(), 0.02), "{on:?}: {found}");
}

/// A cube stands on the ground, and beside it a wall that is higher than the camera.
fn table() -> Table {
    let things = [
        camera(),
        thing("Cube", [0.0, 0.5, 0.0], ""),
        thing("Wall", [6.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["Cube", "Wall"]);
    let high = (Vec3::new(4.0, 40.0, 1.0), Vec3::new(0.0, 20.0, 0.0));
    built(&mut table, "Wall", &[high]);
    table.rounds(3);
    table
}

#[test]
fn something_comes_on_top_of_what_was_clicked() {
    let mut table = table();
    stand(&mut table, [0.0, 5.0, 10.0], [0.0, 0.0, 0.0]);
    comes(&mut table, [0.3, 1.0, 0.2], [0.3, 1.0, 0.2]);
    // The side of the cube leads onto it.
    comes(&mut table, [0.2, 0.4, 0.5], [0.2, 1.0, 0.49]);
    comes(&mut table, [-3.0, 0.0, 2.0], [-3.0, 0.0, 2.0]);
    // Nobody sees the top of the wall, so it stands in front of it.
    let found = click(&mut table, [6.0, 2.0, 0.5]).expect("the ground");
    assert!(found.y.abs() < 0.01 && found.z > 0.7, "{found}");
}

#[test]
fn a_click_into_the_sky_meets_nothing() {
    let mut table = table();
    stand(&mut table, [0.0, 2.0, 10.0], [0.0, 2.0, 0.0]);
    let sky = Vec2::new(100.0, 20.0);
    assert_eq!(place_after_click(table.app.world_mut(), sky), None);
    // Just below the horizon, the ground is very far away.
    let far = Vec2::new(100.0, 305.0);
    assert_eq!(place_after_click(table.app.world_mut(), far), None);
}

#[test]
fn from_a_straight_side_it_comes_where_the_click_is() {
    let mut table = table();
    for (side, on, wanted) in [
        (ViewSide::Front, [0.2, 0.4, 0.5], [0.2, 1.0, 0.49]),
        (ViewSide::Front, [-3.0, 2.0, 0.0], [-3.0, 2.0, 0.0]),
        (ViewSide::Top, [0.2, 1.0, 0.3], [0.2, 1.0, 0.3]),
        (ViewSide::Top, [-3.0, 0.0, 2.0], [-3.0, 0.0, 2.0]),
    ] {
        move_camera(table.app.world_mut(), &CameraMove::Side(side)).expect("it turns");
        table.rest();
        comes(&mut table, on, wanted);
    }
}

#[test]
fn in_a_flat_scene_it_comes_to_the_click() {
    let eye = "bevy_camera::components::Camera2d".to_owned();
    let mut table = Table::with(&[eye, thing("Cube", [0.0; 3], "")], &[]);
    comes(&mut table, [40.0, -30.0, 0.0], [40.0, -30.0, 0.0]);
}
