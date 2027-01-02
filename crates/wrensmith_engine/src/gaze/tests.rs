// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::thread;
use std::time::Duration;

use bevy::camera::{Camera2d, Projection};
use bevy::ecs::query::With;
use bevy::math::{Vec2, Vec3};
use bevy::time::TimeUpdateStrategy;
use wrensmith_link::message::{
    Amount, Button, CameraMove, CameraPlace, CameraStand, Input, Key, PathInProject, Point,
    Position, Scroll, ViewChange, ViewSide,
};

use super::{Eye, Look, now};
use crate::questions::{change_view, move_camera};
use crate::scene;
use crate::tools::table::{SIZE, Table, alt, button, camera, key, shift, thing, to};
use crate::view::ViewCamera;

fn table() -> Table {
    let far = thing("Far", [20.0, 0.0, -5.0], "");
    Table::with(
        &[camera(), thing("Box", [0.0; 3], ""), far],
        &["Box", "Far"],
    )
}

fn go(table: &mut Table, to: &CameraMove) {
    move_camera(table.app.world_mut(), to).expect("it moves");
    table.rest();
}

fn has_depth(table: &mut Table) -> bool {
    let world = table.app.world_mut();
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    let camera = cameras.single_mut(world).expect("a camera");
    matches!(*camera.lens, Projection::Perspective(_))
}

fn letter(letter: char, down: bool) -> Input {
    key(Key::Sign(letter), down)
}

#[test]
fn no_move_of_the_camera_changes_the_scene() {
    let mut table = table();
    let before = table.text();
    for to in [
        CameraMove::Everything,
        CameraMove::Side(ViewSide::Top),
        CameraMove::Side(ViewSide::Free),
    ] {
        go(&mut table, &to);
    }
    table.drag(Button::Middle, &[SIZE / 2.0, SIZE / 3.0]);
    table.rest();
    assert_eq!(table.text(), before);
}

#[test]
fn it_goes_to_what_is_selected_and_to_everything() {
    let mut table = table();
    table.select(&["Far"]);
    go(&mut table, &CameraMove::Selection);
    let look = table.look();
    assert!(
        look.target.abs_diff_eq(Vec3::new(20.0, 0.0, -5.0), 1e-3),
        "{look:?}"
    );
    // The whole cube is in the view, and it fills a good part of it.
    let top = table.in_view(Vec3::new(20.0, 0.5, -4.5)).y;
    let bottom = table.in_view(Vec3::new(20.0, -0.5, -4.5)).y;
    assert!(top > 0.0 && bottom < SIZE.y, "{top} {bottom}");
    assert!(bottom - top > SIZE.y * 0.3, "{top} {bottom}");
    go(&mut table, &CameraMove::Everything);
    for place in [Vec3::new(-0.5, 0.5, 0.5), Vec3::new(20.5, -0.5, -5.5)] {
        let place = table.in_view(place);
        assert!(
            place.min_element() > 0.0 && place.x < SIZE.x && place.y < SIZE.y,
            "{place}"
        );
    }
}

#[test]
fn a_straight_side_has_no_depth_and_comes_back() {
    let mut table = table();
    let before = table.look();
    let sides = [
        (ViewSide::Top, Vec3::NEG_Y),
        (ViewSide::Bottom, Vec3::Y),
        (ViewSide::Front, Vec3::NEG_Z),
        (ViewSide::Back, Vec3::Z),
        (ViewSide::Right, Vec3::NEG_X),
        (ViewSide::Left, Vec3::X),
    ];
    for (side, direction) in sides {
        go(&mut table, &CameraMove::Side(side));
        let forward = table.eye().forward();
        assert!(
            forward.abs_diff_eq(direction, 1e-3),
            "{side:?} looks along {forward}"
        );
        assert!(!has_depth(&mut table), "{side:?}");
        let look = table.look();
        assert!(
            look.target.abs_diff_eq(before.target, 1e-2),
            "{side:?} {look:?}"
        );
        assert!(
            (look.height / before.height - 1.0).abs() < 1e-2,
            "{side:?} {look:?}"
        );
    }
    go(&mut table, &CameraMove::Side(ViewSide::Free));
    assert!(has_depth(&mut table));
    let after = table.look();
    assert!(
        (after.height / before.height - 1.0).abs() < 1e-2,
        "{after:?}"
    );
}

#[test]
fn a_drag_turns_around_what_is_under_the_pointer() {
    let mut table = table();
    let corner = Vec3::new(0.0, 0.0, 0.5);
    let start = table.in_view(corner);
    table.hear(&[alt(true)]);
    let before = table.eye();
    table.drag(
        Button::Left,
        &[
            start,
            start + Vec2::new(60.0, 0.0),
            start + Vec2::new(120.0, 0.0),
        ],
    );
    table.hear(&[alt(false)]);
    table.rest();
    let after = table.eye();
    // Bevy turns it by 0.005 for each point of the way.
    let turned = before.rotation.angle_between(after.rotation);
    assert!((turned - 0.6).abs() < 1e-3, "{turned}: {after:?}");
    let distance = |eye: Vec3| eye.distance(corner);
    let (before, after) = (distance(before.translation), distance(after.translation));
    assert!((before - after).abs() < 1e-2, "{before} {after}");
    assert!(table.in_view(corner).distance(start) < 2.0);
    assert!(table.selected().is_empty(), "it is no click");
}

#[test]
fn the_right_button_with_alt_comes_nearer() {
    let mut table = table();
    let corner = Vec3::new(0.0, 0.0, 0.5);
    let start = table.in_view(corner);
    let before = table.eye();
    table.hear(&[alt(true)]);
    for (way, is_nearer) in [(80.0, true), (-80.0, false)] {
        table.drag(Button::Right, &[start, start + Vec2::new(way, 0.0)]);
        let now = table.eye().translation.distance(corner);
        let was = before.translation.distance(corner);
        assert_eq!(now < was * 0.9, is_nearer, "{now} {was}");
    }
    let after = table.eye();
    let way = after.translation.distance(before.translation);
    assert!(way < 1e-2, "back again: {way}");
    assert!(after.rotation.angle_between(before.rotation) < 1e-3);
}

#[test]
fn a_turn_leaves_a_straight_side() {
    let mut table = table();
    go(&mut table, &CameraMove::Side(ViewSide::Top));
    let height = table.look().height;
    table.hear(&[alt(true)]);
    let middle = SIZE / 2.0;
    table.drag(Button::Left, &[middle, middle + Vec2::new(0.0, -80.0)]);
    table.rest();
    assert!(has_depth(&mut table));
    let after = table.look().height;
    // It is measured at the top of the box now, which is half a metre nearer.
    assert!((after / height - 1.0).abs() < 0.1, "{height} {after}");
}

#[test]
fn a_right_click_keeps_a_straight_side_and_a_flight_leaves_it() {
    let middle = SIZE / 2.0;
    let ways = [
        (to(middle + Vec2::new(60.0, 0.0)), true),
        (letter('w', true), true),
        (to(middle), false),
    ];
    for (input, flies) in ways {
        let mut table = table();
        go(&mut table, &CameraMove::Side(ViewSide::Top));
        let before = table.look();
        table.hear(&[to(middle), button(Button::Right, true)]);
        table.rounds(2);
        assert_eq!(table.look(), before, "the button alone moves nothing");
        table.hear(std::slice::from_ref(&input));
        table.rounds(1);
        assert_eq!(has_depth(&mut table), flies, "{input:?}");
        table.hear(&[letter('w', false), button(Button::Right, false)]);
        table.rest();
        assert_eq!(has_depth(&mut table), flies, "{input:?}");
    }
}

#[test]
fn the_middle_button_holds_the_scene_under_the_pointer() {
    // Alt with it is a habit from Unreal, and does the same.
    for with_alt in [false, true] {
        let mut table = table();
        let corner = Vec3::new(0.0, 0.0, 0.5);
        let start = table.in_view(corner);
        let end = start + Vec2::new(150.0, -70.0);
        let before = table.eye().rotation;
        table.hear(&[alt(with_alt), to(start), button(Button::Middle, true)]);
        table.hear(&[to(end)]);
        table.rounds(1);
        let there = table.in_view(corner);
        assert!(there.distance(end) < 0.5, "{there} is not at {end}");
        assert_eq!(table.eye().rotation, before, "it slides and does not turn");
        table.hear(&[button(Button::Middle, false), alt(false)]);
        table.rest();
    }
}

/// The hand goes 200 points in 200 ms and lets go while it moves. The engine sees it in so many rounds.
fn drag_and_let_go(table: &mut Table, with: Button, rounds: u16) {
    let start = SIZE / 2.0 - Vec2::new(100.0, 0.0);
    table.hear(&[to(start), button(with, true)]);
    for round in 1..=rounds {
        thread::sleep(Duration::from_millis(200) / u32::from(rounds));
        let way = 200.0 * f32::from(round) / f32::from(rounds);
        table.hear(&[to(start + Vec2::new(way, 0.0))]);
    }
    table.hear(&[button(with, false)]);
}

#[test]
fn the_camera_stops_with_the_hand_at_every_speed_of_the_computer() {
    // That is 10, 30, 60, 120 and 240 in a second.
    for rounds in [2, 6, 12, 24, 48] {
        let mut table = table();
        table.hear(&[alt(true)]);
        let before = table.eye();
        drag_and_let_go(&mut table, Button::Left, rounds);
        let after = table.eye();
        let turned = before.rotation.angle_between(after.rotation);
        assert!((turned - 1.0).abs() < 1e-3, "{turned} with {rounds} rounds");
        table.rest();
        assert_eq!(table.eye(), after, "it went on with {rounds} rounds");

        table.hear(&[alt(false)]);
        let middle = table.look().target;
        let start = table.in_view(middle);
        drag_and_let_go(&mut table, Button::Middle, rounds);
        let after = table.eye();
        let slid = table.in_view(middle) - start;
        assert!(
            slid.distance(Vec2::new(200.0, 0.0)) < 0.5,
            "{slid} with {rounds} rounds"
        );
        table.rest();
        assert_eq!(table.eye(), after, "it slid on with {rounds} rounds");
    }
}

/// The wheel and the trackpad move the camera themselves, without the controller of Bevy.
#[test]
fn the_wheel_goes_as_far_in_one_round_as_in_many() {
    let lines = |y| Scroll::Lines {
        by: Point::new(0.0, y).expect("a way"),
    };
    let pixels = |y| Scroll::Pixels {
        by: Point::new(0.0, y).expect("a way"),
    };
    for by in [lines(-1.0), pixels(-13.0)] {
        for is_slide in [false, true] {
            let looks = [(1, 6), (6, 1)].map(|(rounds, together)| {
                let mut table = table();
                table.hear(&[to(SIZE / 2.0), shift(is_slide)]);
                let before = table.look();
                for _ in 0..rounds {
                    table.hear(&vec![Input::Wheel { by }; together]);
                }
                let after = table.look();
                table.rest();
                assert_eq!(table.look(), after, "it went on");
                assert_ne!(before, after, "it did not move");
                after
            });
            let [once, often] = looks;
            assert!(
                once.target.abs_diff_eq(often.target, 1e-3)
                    && (once.height - often.height).abs() < 1e-3,
                "{once:?} {often:?}"
            );
        }
    }
}

#[test]
fn the_wheel_comes_nearer_to_what_is_under_the_pointer() {
    let mut table = table();
    let corner = Vec3::new(0.5, 0.5, 0.5);
    for side in [ViewSide::Free, ViewSide::Front] {
        go(&mut table, &CameraMove::Side(side));
        let place = table.in_view(corner - Vec3::new(0.05, 0.05, 0.0));
        let before = table.look().height;
        let by = Point::new(0.0, -3.0).expect("a way");
        let wheel = Input::Wheel {
            by: Scroll::Lines { by },
        };
        table.hear(&[to(place), wheel]);
        table.rest();
        let after = table.look().height;
        assert!(after < before * 0.8, "{side:?}: {before} {after}");
        let there = table.in_view(corner - Vec3::new(0.05, 0.05, 0.0));
        assert!(
            there.distance(place) < 1.0,
            "{side:?}: {there} is not at {place}"
        );
    }
}

#[test]
fn it_flies_while_the_right_button_is_down() {
    let mut table = table();
    let start = table.eye().translation;
    table.hear(&[letter('w', true)]);
    table.rounds(5);
    assert_eq!(table.eye().translation, start, "the button is up");
    table.hear(&[
        letter('w', false),
        to(SIZE / 2.0),
        button(Button::Right, true),
    ]);
    table.rounds(3);
    // The first round after a long rest must not jump.
    std::thread::sleep(std::time::Duration::from_millis(300));
    table.hear(&[letter('w', true)]);
    let gone = table.eye().translation.distance(start);
    assert!(gone < 0.2, "it jumps by {gone}");
    std::thread::sleep(std::time::Duration::from_millis(100));
    table.rounds(1);
    let now = table.eye().translation;
    assert!(now.z < start.z - 0.2, "{now} is not nearer than {start}");
    table.hear(&[to(SIZE / 2.0 + Vec2::new(100.0, 0.0))]);
    let turned = table.eye().forward();
    assert!(turned.x > 0.05, "it looks along {turned}");
    table.hear(&[letter('w', false), button(Button::Right, false)]);
    table.rest();
}

#[test]
fn up_and_down_can_be_the_other_way_round() {
    for up_is_down in [false, true] {
        let mut table = table();
        let change = [ViewChange::UpIsDown(up_is_down)];
        let state = change_view(table.app.world_mut(), &change).expect("it changes");
        assert_eq!(state.up_is_down, up_is_down);
        table.hear(&[to(SIZE / 2.0), button(Button::Right, true)]);
        table.hear(&[to(SIZE / 2.0 + Vec2::new(60.0, -60.0))]);
        let forward = table.eye().forward();
        assert_eq!(forward.y < 0.0, up_is_down, "{forward}");
        assert!(forward.x > 0.01, "left and right stay: {forward}");
        table.hear(&[button(Button::Right, false)]);
        table.rest();
    }
}

#[test]
fn it_goes_faster_from_far_away() {
    let mut ways = Vec::new();
    for distance in [10.0, 1000.0] {
        let mut table = table();
        let place = |z| Position::new(0.0, 0.0, z).expect("a place");
        let stand = CameraStand {
            at: place(distance),
            target: place(0.0),
        };
        go(&mut table, &CameraMove::Stand(stand));
        let start = table.eye().translation;
        // Beside every thing, where only the distance to the middle counts.
        let from = Vec2::new(100.0, 100.0);
        table.hear(&[to(from), button(Button::Middle, true)]);
        table.hear(&[to(from + Vec2::new(100.0, 0.0))]);
        // Bevy asks the system for the time here. A pointer that moved just before would let the view
        // slide on.
        for _ in 0..20 {
            table.rounds(1);
            thread::sleep(Duration::from_millis(10));
        }
        table.hear(&[button(Button::Middle, false)]);
        table.rest();
        let slid = table.eye().translation.distance(start);
        let start = table.eye().translation;
        let by = Point::new(0.0, -1.0).expect("a way");
        let by = Scroll::Lines { by };
        table.hear(&[Input::Wheel { by }]);
        table.rest();
        ways.push([slid, table.eye().translation.distance(start)]);
    }
    let [near, far] = ways.as_slice() else {
        panic!("{ways:?}");
    };
    for (near, far) in near.iter().zip(far) {
        assert!((far / near / 100.0 - 1.0).abs() < 0.05, "{near} {far}");
    }
}

#[test]
fn a_look_without_end_has_a_limit() {
    let most = f32::MAX;
    let place = |x, y, z| Position::new(x, y, z).expect("a place");
    let amount = |by| Amount::new(by).expect("a number");
    let back = |side, height| {
        CameraMove::Return(CameraPlace {
            camera: CameraStand {
                at: place(0.0, 0.0, 10.0),
                target: place(0.0, 0.0, 0.0),
            },
            side,
            height: amount(height),
        })
    };
    let (right, up) = (amount(most), amount(most));
    for to in [
        back(ViewSide::Free, most),
        back(ViewSide::Free, 1e-40),
        back(ViewSide::Top, most),
        CameraMove::Pan { right, up },
        CameraMove::Zoom {
            factor: amount(1e-40),
        },
    ] {
        let mut table = table();
        table.select(&["Box"]);
        go(&mut table, &to);
        let eye = table.eye();
        assert!(eye.is_finite(), "{to:?}: {eye:?}");
        go(&mut table, &CameraMove::Everything);
        assert!(
            table.eye().translation.length() < 1e4,
            "it finds nothing back"
        );
    }
}

#[test]
fn it_stands_where_somebody_says() {
    let mut table = table();
    let place = |x, y, z| Position::new(x, y, z).expect("a place");
    let stand = CameraStand {
        at: place(5.0, 5.0, 5.0),
        target: place(0.0, 1.0, 0.0),
    };
    go(&mut table, &CameraMove::Stand(stand));
    let eye = table.eye().translation;
    assert!(eye.abs_diff_eq(Vec3::splat(5.0), 1e-2), "{eye}");
    let target = table.look().target;
    assert!(target.abs_diff_eq(Vec3::Y, 1e-2), "{target}");
    let nowhere = CameraStand {
        at: stand.at,
        target: stand.at,
    };
    assert!(move_camera(table.app.world_mut(), &CameraMove::Stand(nowhere)).is_err());
    let nothing = Amount::new(0.0).expect("a number");
    let zoom = CameraMove::Zoom { factor: nothing };
    assert!(move_camera(table.app.world_mut(), &zoom).is_err());
}

#[test]
fn each_open_scene_keeps_its_camera() {
    let mut table = table();
    go(&mut table, &CameraMove::Side(ViewSide::Top));
    let factor = Amount::new(3.0).expect("a number");
    go(&mut table, &CameraMove::Zoom { factor });
    let before = table.look();
    let first = table.path.clone();
    let other = PathInProject::try_from("assets/b.bsn".to_owned()).expect("a path");
    let (deep, flat) = (camera(), "bevy_camera::components::Camera2d");
    table.show(&other, flat);
    table.rest();
    assert_ne!(table.look(), before);
    // The way that is still going on there ends with the scene.
    let up = Amount::new(500.0).expect("a number");
    let right = Amount::default();
    move_camera(table.app.world_mut(), &CameraMove::Pan { right, up }).expect("it moves");
    let there = now(table.app.world_mut()).expect("a camera");
    table.show(&first, &deep);
    table.rest();
    let after = table.look();
    assert!(
        after.target.abs_diff_eq(before.target, 1e-3),
        "{after:?} {before:?}"
    );
    assert!(
        after.turn.angle_between(before.turn) < 1e-3,
        "{after:?} {before:?}"
    );
    assert!(
        (after.height / before.height - 1.0).abs() < 1e-3,
        "{after:?} {before:?}"
    );
    assert!(!has_depth(&mut table));
    // The flat scene is still flat, at the end of its way.
    table.show(&other, flat);
    table.rest();
    let after = now(table.app.world_mut()).expect("a camera");
    assert!(
        after.0.target.abs_diff_eq(there.0.target, 1e-2),
        "{after:?} {there:?}"
    );
    let world = table.app.world_mut();
    let mut flat = world.query_filtered::<(), (With<ViewCamera>, With<Camera2d>)>();
    assert_eq!(flat.iter(world).count(), 1);
    // A scene that closes forgets it.
    scene::forget(world, &first);
    table.show(&first, &deep);
    table.rest();
    assert!(has_depth(&mut table));
}

#[test]
fn the_app_brings_a_view_back() {
    for side in [ViewSide::Free, ViewSide::Left] {
        let mut old = table();
        go(&mut old, &CameraMove::Side(side));
        let factor = Amount::new(2.0).expect("a number");
        go(&mut old, &CameraMove::Zoom { factor });
        let state = change_view(old.app.world_mut(), &[]).expect("how it stands");
        // The engine started again.
        let mut new = table();
        let place = CameraPlace {
            camera: state.camera,
            side: state.side,
            height: state.height,
        };
        go(&mut new, &CameraMove::Return(place));
        let same = change_view(new.app.world_mut(), &[]).expect("how it stands");
        let (one, other) = (old.look(), new.look());
        assert!(
            one.target.abs_diff_eq(other.target, 1e-2),
            "{one:?} {other:?}"
        );
        assert!(
            one.turn.angle_between(other.turn) < 1e-2,
            "{one:?} {other:?}"
        );
        assert!(
            (one.height / other.height - 1.0).abs() < 1e-2,
            "{one:?} {other:?}"
        );
        assert_eq!(state.side, same.side);
    }
}

#[test]
fn the_speed_of_a_flight_comes_from_a_choice_and_from_the_wheel() {
    let mut table = table();
    let eight = Amount::new(8.0).expect("a number");
    let state = change_view(table.app.world_mut(), &[ViewChange::Speed(eight)]).expect("a speed");
    assert_eq!(state.speed, eight);
    let by = Point::new(0.0, -1.0).expect("a way");
    table.hear(&[to(SIZE / 2.0), button(Button::Right, true)]);
    table.hear(&[Input::Wheel {
        by: Scroll::Lines { by },
    }]);
    table.rounds(1);
    table.hear(&[button(Button::Right, false)]);
    table.rest();
    let state = change_view(table.app.world_mut(), &[]).expect("it stands");
    assert!(state.speed > eight, "{state:?}");
}

/// The app sends a small part of a step again and again while a key stays down.
#[test]
fn many_small_moves_in_a_row_go_evenly_and_stop_soon() {
    let number = |number| Amount::new(number).expect("a number");
    let none = number(0.0);
    let moves = [
        CameraMove::Orbit {
            right: number(2.0),
            up: none,
        },
        CameraMove::Pan {
            right: number(10.0),
            up: none,
        },
        CameraMove::Zoom {
            factor: number(1.03),
        },
    ];
    for to in moves {
        let mut table = table();
        // A busy computer would make one step longer, and the camera then goes further in it.
        let step = TimeUpdateStrategy::ManualDuration(Duration::from_millis(16));
        table.app.insert_resource(step);
        let start = table.look();
        let mut ways = vec![0.0];
        // As far as it got, whatever moves.
        let way = |look: Look| {
            look.turn.angle_between(start.turn)
                + look.target.distance(start.target)
                + (start.height / look.height).ln().abs()
        };
        for _ in 0..30 {
            move_camera(table.app.world_mut(), &to).expect("it moves");
            table.rounds(2);
            ways.push(way(table.look()));
        }
        let held = *ways.last().expect("a way");
        table.rest();
        let whole = way(table.look());
        assert!(held > whole * 0.7, "{to:?}: {held} of {whole}");
        let steps = ways.windows(2).skip(10).map(|two| two[1] - two[0]);
        let most = steps.fold(0.0_f32, f32::max);
        assert!(most < whole / 30.0 * 3.0, "{to:?} jumps: {most} of {whole}");
    }
}

#[test]
fn a_camera_turns_to_the_side_that_was_asked_for() {
    let number = |number| Amount::new(number).expect("a number");
    let mut table = table();
    let (before, target) = (table.eye(), table.look().target);
    let (right, up) = (number(30.0), number(20.0));
    go(&mut table, &CameraMove::Orbit { right, up });
    let after = table.eye();
    let seen = before
        .to_matrix()
        .inverse()
        .transform_point3(after.translation);
    assert!(seen.x > 0.1 && seen.y > 0.1, "{seen} is not right and up");
    let gone = before.translation.distance(target) - after.translation.distance(target);
    assert!(gone.abs() < 1e-2, "it keeps its distance: {gone}");
}
