// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looking through a camera of the scene, which goes along with the view.

use bevy::camera::Projection;
use bevy::ecs::query::With;
use bevy::math::{Quat, Vec2, Vec3};
use bevy::transform::components::Transform;
use wrensmith_link::message::{
    Amount, CameraMove, HideAndLock, Input, PathInProject, Point, Refusal, Scroll, ThingAt,
    ThingNumber, ViewSide,
};
use wrensmith_scene::{Edit, ThingId};

use crate::gaze::Through;
use crate::questions::move_camera;
use crate::select::HiddenOrLocked;
use crate::tools::table::{Table, edits_of, thing, to};
use crate::view::ViewCamera;

const CAMERA: &str = "bevy_camera::components::Camera3d";
const PLACE: &str = "bevy_transform::components::transform::Transform";
const LENS: &str = "bevy_camera::projection::Projection::Perspective( \
    bevy_camera::projection::PerspectiveProjection { fov: 0.5 })";

/// As the app writes it. Bevy has no usual values for those that are left out.
const WITHOUT_DEPTH: &str = "bevy_camera::projection::Projection::Orthographic( \
    bevy_camera::projection::OrthographicProjection { near: 0.0, far: 1000.0, \
    viewport_origin: glam::Vec2 { x: 0.5, y: 0.5 }, \
    scaling_mode: bevy_camera::projection::ScalingMode::FixedVertical { viewport_height: 10.0 }, \
    scale: 1.0, area: bevy_math::rects::rect::Rect { \
    min: glam::Vec2 { x: -1.0, y: -1.0 }, max: glam::Vec2 { x: 1.0, y: 1.0 } } })";

fn go(table: &mut Table, to: &CameraMove) {
    move_camera(table.app.world_mut(), to).expect("it moves");
    table.rest();
    table.rounds(2);
}

fn number(table: &Table, name: &str) -> ThingNumber {
    ThingNumber(table.thing(name).number())
}

fn through(table: &mut Table, name: &str) {
    let to = CameraMove::Through(number(table, name));
    go(table, &to);
}

fn turn(table: &mut Table) {
    let by = |by| Amount::new(by).expect("a number");
    let (right, up) = (by(40.0), by(25.0));
    go(table, &CameraMove::Orbit { right, up });
}

fn slide(table: &mut Table) {
    let by = |by| Amount::new(by).expect("a number");
    let (right, up) = (by(120.0), by(30.0));
    go(table, &CameraMove::Pan { right, up });
}

fn looks_at(table: &Table) -> Option<ThingId> {
    table.app.world().resource::<Through>().thing()
}

/// Returns what the app hears about the camera.
fn news(table: &mut Table) -> Vec<ThingAt> {
    table.app.world_mut().resource_mut::<Through>().news()
}

fn angle(table: &mut Table) -> f32 {
    let world = table.app.world_mut();
    let mut lenses = world.query_filtered::<&Projection, With<ViewCamera>>();
    match lenses.single(world) {
        Ok(Projection::Perspective(lens)) => lens.fov,
        _ => 0.0,
    }
}

fn is_near(one: &Transform, other: &Transform) -> bool {
    one.translation.abs_diff_eq(other.translation, 1e-3)
        && one.rotation.angle_between(other.rotation) < 2e-3
}

/// Whether the camera stands in the world where the view looks from.
fn stands_together(table: &mut Table, name: &str) -> bool {
    let (eye, place) = (table.eye(), table.place(name));
    eye.translation.abs_diff_eq(place.translation(), 1e-3)
        && eye.forward().angle_between(*place.forward()) < 2e-3
}

/// Writes each move as the app does. Returns how many there were.
fn write(table: &mut Table) -> usize {
    let news = news(table);
    for place in &news {
        let edits = edits_of(table.document(), std::slice::from_ref(place));
        table.edits(edits);
        table.rounds(2);
    }
    news.len()
}

fn in_a_crane() -> Table {
    let eye = format!("{CAMERA} {LENS} {}", thing("Eye", [1.0, 2.0, 3.0], ""));
    let crane = format!(
        "#Crane {PLACE} {{ translation: glam::Vec3 {{ x: 5.0 }}, \
         rotation: glam::Quat {{ x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }} }} \
         bevy_ecs::hierarchy::Children [ {eye} ]"
    );
    let first = format!("{CAMERA} {}", thing("First", [0.0, 0.0, 10.0], ""));
    Table::with(&[first, crane, thing("Box", [0.0; 3], "")], &["Box"])
}

#[test]
fn a_camera_goes_along_with_the_view_and_each_move_is_one_step() {
    let mut table = in_a_crane();
    turn(&mut table);
    let (mine, lens) = (table.eye(), angle(&mut table));
    through(&mut table, "Eye");
    assert!(stands_together(&mut table, "Eye"));
    assert!((angle(&mut table) - 0.5).abs() < 1e-6, "its own lens");
    let (before, steps) = (table.eye(), table.steps());

    slide(&mut table);
    let moved = table.eye();
    assert!(!is_near(&moved, &before));
    assert!(stands_together(&mut table, "Eye"), "in the picture");
    assert_eq!(table.steps(), steps, "only the app makes edits");
    assert_eq!(write(&mut table), 1);
    assert_eq!(table.steps(), steps + 1);
    assert!(is_near(&table.eye(), &moved));
    assert!(stands_together(&mut table, "Eye"));

    // The step goes back, and the view with it.
    table.undo();
    assert!(is_near(&table.eye(), &before));
    assert!(stands_together(&mut table, "Eye"));
    assert_eq!(news(&mut table), []);

    go(&mut table, &CameraMove::Back {});
    assert!(is_near(&table.eye(), &mine));
    assert!((angle(&mut table) - lens).abs() < 1e-6);
    assert_eq!(looks_at(&table), None);
    assert_eq!(news(&mut table), []);
}

#[test]
fn the_view_follows_what_somebody_else_does_with_the_camera() {
    let mut table = in_a_crane();
    through(&mut table, "Eye");
    let set = |thing, part: &str, field: &str, value: &str| Edit::SetValue {
        things: vec![thing],
        part: part.to_owned(),
        field: field.parse().expect("a field"),
        value: value.to_owned(),
    };
    let crane = table.thing("Crane");
    table.edits(vec![set(crane, PLACE, "translation.y", "7.0")]);
    table.rounds(2);
    assert!(stands_together(&mut table, "Eye"));
    assert!((table.eye().translation.y - 9.0).abs() < 1e-3);
    assert_eq!(news(&mut table), []);

    let eye = table.thing("Eye");
    table.edits(vec![Edit::Remove { things: vec![eye] }]);
    table.rounds(2);
    assert_eq!(looks_at(&table), None, "the camera is gone");
}

#[test]
fn a_locked_camera_and_the_view_stay() {
    let mut table = in_a_crane();
    through(&mut table, "Eye");
    let before = table.eye();
    let locked = vec![number(&table, "Eye")];
    let lock = HideAndLock {
        scene: table.path.clone(),
        hidden: Vec::new(),
        locked,
    };
    table
        .app
        .world_mut()
        .resource_mut::<HiddenOrLocked>()
        .set(lock);
    table.rounds(2);
    turn(&mut table);
    slide(&mut table);
    assert!(is_near(&table.eye(), &before));
    assert_eq!(news(&mut table), []);
}

#[test]
fn another_way_to_a_place_leaves_the_camera_where_it_is() {
    for to in [
        CameraMove::Side(ViewSide::Top),
        CameraMove::Everything,
        CameraMove::Selection,
    ] {
        let mut table = in_a_crane();
        through(&mut table, "Eye");
        let place = table.place("Eye");
        go(&mut table, &to);
        assert_eq!(table.app.world().resource::<Through>().thing(), None);
        assert_eq!(table.place("Eye"), place, "{to:?}");
    }
}

fn wheel(table: &mut Table, lines: f32) {
    let by = Scroll::Lines {
        by: Point::new(0.0, lines).expect("a way"),
    };
    table.hear(&[to(Vec2::new(300.0, 200.0)), Input::Wheel { by }]);
}

/// More lines come while the first edit is on its way, and the view must not go back to that one.
#[test]
fn every_line_of_the_wheel_is_told_and_the_last_one_counts() {
    let mut table = in_a_crane();
    through(&mut table, "Eye");
    let before = table.eye();
    for _ in 0..4 {
        wheel(&mut table, -1.0);
    }
    let moved = table.eye();
    assert!(!is_near(&moved, &before));
    assert_eq!(write(&mut table), 4);
    assert!(is_near(&table.eye(), &moved), "the view stays");
    assert!(stands_together(&mut table, "Eye"));
    assert_eq!(news(&mut table), []);
    table.undo();
    table.rounds(2);
    assert!(stands_together(&mut table, "Eye"));
    assert_eq!(news(&mut table), []);
}

/// The person takes a step back while the app does not have the next move yet.
#[test]
fn an_undo_before_the_last_move_is_written_leaves_both_together() {
    let mut table = in_a_crane();
    through(&mut table, "Eye");
    let before = table.eye();
    slide(&mut table);
    assert_eq!(write(&mut table), 1);
    slide(&mut table);
    let last = table.eye();
    table.undo();
    table.rounds(2);
    assert!(is_near(&table.eye(), &before), "the undo counts");
    assert!(stands_together(&mut table, "Eye"));
    // It comes now, as another step.
    assert_eq!(write(&mut table), 1);
    assert!(is_near(&table.eye(), &last));
    assert!(stands_together(&mut table, "Eye"));
    table.undo();
    table.rounds(2);
    assert!(is_near(&table.eye(), &before));
    assert_eq!(news(&mut table), []);
}

/// The app writes the last move after the view left the camera, also when it went right on to another one.
#[test]
fn a_move_right_before_the_end_is_not_lost() {
    for other in [None, Some("First")] {
        let mut table = in_a_crane();
        through(&mut table, "Eye");
        let by = Amount::new(120.0).expect("a number");
        let (up, right) = (by, by);
        move_camera(table.app.world_mut(), &CameraMove::Pan { right, up }).expect("it moves");
        let before = table.eye();
        // In the middle of its way.
        while is_near(&table.eye(), &before) {
            table.app.update();
        }
        let moved = table.eye();
        assert_eq!(news(&mut table), [], "it still moves");
        let to = other.map_or(CameraMove::Back {}, |name| {
            CameraMove::Through(number(&table, name))
        });
        move_camera(table.app.world_mut(), &to).expect("it goes");
        table.rest();
        table.rounds(2);
        assert_eq!(write(&mut table), 1, "{other:?}");
        let place = table.place("Eye");
        assert!(place.translation().abs_diff_eq(moved.translation, 1e-3));
    }
}

#[test]
fn the_last_move_is_told_when_another_scene_comes() {
    let mut table = in_a_crane();
    through(&mut table, "Eye");
    slide(&mut table);
    news(&mut table);
    let moved = {
        slide(&mut table);
        table.eye()
    };
    let text = table.text();
    let other = PathInProject::try_from("assets/b.bsn".to_owned()).expect("a path");
    table.show(&other, &text);
    assert_eq!(looks_at(&table), None);
    let last = news(&mut table).pop().expect("the last place");
    let at = Vec3::from(last.translation.expect("a place"));
    let crane = Transform::from_xyz(5.0, 0.0, 0.0)
        .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    assert!(
        crane
            .transform_point(at)
            .abs_diff_eq(moved.translation, 1e-3)
    );
}

/// Something around the camera is larger in one direction than in another.
#[test]
fn a_camera_in_something_scaled_goes_along_too() {
    for scale in ["x: 2.0, y: 2.0, z: 2.0", "x: 3.0, y: 1.0, z: 0.5"] {
        let eye = format!("{CAMERA} {}", thing("Eye", [1.0, 2.0, 3.0], ""));
        let crane = format!(
            "#Crane {PLACE} {{ scale: glam::Vec3 {{ {scale} }} }} bevy_ecs::hierarchy::Children [ {eye} ]"
        );
        let mut table = Table::with(&[crane, thing("Box", [0.0; 3], "")], &["Box"]);
        through(&mut table, "Eye");
        let before = table.eye();
        slide(&mut table);
        turn(&mut table);
        let moved = table.eye();
        assert!(!is_near(&moved, &before), "{scale}");
        write(&mut table);
        assert!(is_near(&table.eye(), &moved), "{scale}");
        assert!(stands_together(&mut table, "Eye"), "{scale}");
        assert_eq!(news(&mut table), [], "{scale}");
    }
}

/// Nothing gets larger when a camera without depth comes nearer, and the wheel would only push it aside.
#[test]
fn the_wheel_does_nothing_for_a_camera_without_depth() {
    let flat = "bevy_camera::components::Camera2d";
    for (part, is_flat) in [
        (format!("{CAMERA} {WITHOUT_DEPTH}"), false),
        (flat.to_owned(), true),
    ] {
        let eye = format!("{part} {}", thing("Eye", [0.0, 1.0, 8.0], ""));
        let mut table = Table::with(&[eye, thing("Box", [0.0; 3], "")], &["Box"]);
        through(&mut table, "Eye");
        let before = table.eye();
        wheel(&mut table, -3.0);
        assert!(
            is_near(&table.eye(), &before),
            "{:?} {before:?}",
            table.eye()
        );
        let factor = Amount::new(2.0).expect("a number");
        go(&mut table, &CameraMove::Zoom { factor });
        assert!(is_near(&table.eye(), &before), "flat: {is_flat}");
        assert_eq!(news(&mut table), [], "flat: {is_flat}");
        slide(&mut table);
        assert_eq!(write(&mut table), 1, "flat: {is_flat}");
    }
}

/// A view without depth stands far back while it moves, and the camera must not.
#[test]
fn a_camera_without_depth_keeps_its_distance() {
    let eye = format!(
        "{CAMERA} {WITHOUT_DEPTH} {}",
        thing("Eye", [0.0, 1.0, 8.0], "")
    );
    let mut table = Table::with(&[eye, thing("Box", [0.0; 3], "")], &["Box"]);
    through(&mut table, "Eye");
    let world = table.app.world_mut();
    let mut lenses = world.query_filtered::<&Projection, With<ViewCamera>>();
    let lens = lenses.single(world);
    assert!(matches!(lens, Ok(Projection::Orthographic(_))), "{lens:?}");
    slide(&mut table);
    let eye = table.eye();
    assert!((eye.translation.z - 8.0).abs() < 1e-2, "{eye:?}");
    assert!(eye.translation.x > 0.0);
    assert!(stands_together(&mut table, "Eye"));
}

#[test]
fn only_a_camera_can_be_looked_through() {
    let mut table = in_a_crane();
    let to = CameraMove::Through(number(&table, "Box"));
    let refused = move_camera(table.app.world_mut(), &to);
    assert_eq!(refused, Err(Refusal::NoSuchThing));
}
