// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A drag of a handle that something comes in between.

use bevy::camera::Camera;
use bevy::ecs::query::With;
use bevy::gizmos::transform_gizmo::{TransformGizmoSettings, TransformGizmoState};
use bevy::math::{Quat, Vec2, Vec3};
use bevy::transform::components::{GlobalTransform, Transform};
use bevy::window::{CursorGrabMode, CursorOptions};
use wrensmith_link::message::{
    Amount, Button, CameraMove, CameraStand, HandleSpace, HandleTool, Input, Key, MoveThings,
    NamedKey, PathInProject, PixelSize, Position, SceneAuthor, SnapSteps, Text, ThingMove,
    ThingNumber, ViewChange, ViewSize,
};
use wrensmith_scene::{Author, Command, Edit};

use super::{change, near, undo};
use crate::questions::{change_view, move_camera, move_things};
use crate::scene::{self, KnownTypes, Scenes, opened, split_done};
use crate::tools::hand::Hand;
use crate::tools::handles::Pivot;
use crate::tools::outside::dragged;
use crate::tools::table::{Table, button, camera, shift, thing, to};
use crate::view::ViewCamera;

/// Two cubes, and the tool that moves them.
fn table() -> Table {
    let things = [
        camera(),
        thing("One", [0.0; 3], ""),
        thing("Two", [2.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["One", "Two"]);
    change(&mut table, &[ViewChange::Tool(HandleTool::Move)]);
    table
}

/// Presses the button on the handle to the right of a place, and returns where that is.
fn grab(table: &mut Table, middle: Vec3) -> Vec2 {
    let start = table.in_view(middle) + Vec2::new(50.0, 0.0);
    table.hear(&[to(start), button(Button::Left, true)]);
    start
}

fn drag_on(table: &mut Table, start: Vec2, by: f32) {
    table.hear(&[to(start + Vec2::new(by, 0.0))]);
}

fn escape(table: &mut Table) {
    for down in [true, false] {
        table.hear(&[super::key(Key::Named(NamedKey::Escape), down)]);
    }
    table.hear(&[button(Button::Left, false)]);
}

fn x_of(table: &Table, name: &str) -> f32 {
    table.inner_place(name).translation.x
}

/// Somebody else edits while a person drags.
fn an_agent_moves(table: &mut Table, name: &str) {
    let tool = Text::shortened("a tool");
    let task = Text::shortened("a task");
    let question = MoveThings {
        scene: table.path.clone(),
        things: vec![ThingNumber(table.thing(name).number())],
        by: ThingMove::Move(Position::new(0.0, 1.0, 0.0).expect("a way")),
        space: HandleSpace::World,
        author: SceneAuthor::Agent { tool, task },
    };
    move_things(table.app.world_mut(), &question).expect("it moves");
    table.rounds(2);
}

fn next_redo(table: &Table) -> Option<wrensmith_scene::StepId> {
    let scenes = table.app.world().resource::<Scenes>();
    scenes.get(&table.path).expect("a scene").scene.next_redo()
}

#[test]
fn another_scene_in_the_view_ends_a_drag() {
    let mut table = table();
    table.select(&["One"]);
    let start = grab(&mut table, Vec3::ZERO);
    drag_on(&mut table, start, 40.0);
    let before = table.text();
    let other = PathInProject::try_from("assets/b.bsn".to_owned()).expect("a path");
    let text = format!("bevy_ecs::hierarchy::Children [ {} ]", camera());
    scene::add(table.app.world_mut(), opened(&other, &text));
    drag_on(&mut table, start, 120.0);
    assert_eq!(table.text(), before, "the scene behind it moved");
    escape(&mut table);
    assert_eq!(table.text(), before);
    table.rest();
}

/// The things of a scene that is opened again get the same numbers as others had before.
#[test]
fn a_scene_that_is_opened_again_ends_a_drag() {
    for closes in ["the scene", "the project", "nothing"] {
        let mut table = table();
        table.select(&["One"]);
        let start = grab(&mut table, Vec3::ZERO);
        drag_on(&mut table, start, 40.0);
        let path = table.path.clone();
        let world = table.app.world_mut();
        match closes {
            "the scene" => drop(scene::close(world, &path).expect("it was open")),
            "the project" => drop(scene::close_all(world)),
            _ => {}
        }
        if closes != "nothing" {
            assert_eq!(*world.resource::<Hand>(), Hand::Idle, "{closes}");
        }
        let things = [camera(), thing("Three", [0.0, 3.0, 0.0], "")].join(" -- ");
        let text = format!("bevy_ecs::hierarchy::Children [ {things} ]");
        scene::add(world, opened(&path, &text));
        let before = table.text();
        drag_on(&mut table, start, 120.0);
        assert_eq!(table.text(), before, "something else moved");
        table.hear(&[button(Button::Left, false)]);
        table.rest();
    }
}

#[test]
fn escape_puts_a_thing_back_also_after_an_edit_of_an_agent() {
    for goes_on in [true, false] {
        let mut table = table();
        table.select(&["One"]);
        let start = grab(&mut table, Vec3::ZERO);
        drag_on(&mut table, start, 80.0);
        an_agent_moves(&mut table, "Two");
        if goes_on {
            drag_on(&mut table, start, 120.0);
        }
        assert!(x_of(&table, "One") > 0.5);
        escape(&mut table);
        assert_eq!(table.inner_place("One").translation, Vec3::ZERO);
        let two = table.inner_place("Two").translation;
        assert_eq!(two, Vec3::new(2.0, 1.0, 0.0), "the edit of the agent stays");
    }
}

#[test]
fn escape_leaves_a_thing_where_an_agent_put_it() {
    let mut table = table();
    table.select(&["One", "Two"]);
    let start = grab(&mut table, Vec3::X);
    drag_on(&mut table, start, 80.0);
    // The agent asked for a way up, and the drag that goes back is not in it.
    an_agent_moves(&mut table, "One");
    escape(&mut table);
    assert_eq!(table.inner_place("One").translation, Vec3::Y);
    let two = table.inner_place("Two").translation;
    assert_eq!(two, Vec3::new(2.0, 0.0, 0.0), "nobody else moved this one");
}

#[test]
fn escape_takes_the_size_of_a_thing_with_a_long_number_back() {
    let things = [
        camera(),
        thing("One", [0.313_123_4, 0.0, 0.0], ""),
        thing("Two", [2.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["One", "Two"]);
    change(&mut table, &[ViewChange::Tool(HandleTool::Scale)]);
    table.select(&["One"]);
    let before = table.inner_place("One");
    let start = grab(&mut table, before.translation);
    drag_on(&mut table, start, 40.0);
    assert_ne!(table.inner_place("One").scale, before.scale);
    an_agent_moves(&mut table, "Two");
    escape(&mut table);
    assert_eq!(table.inner_place("One"), before);
}

/// Where the pointer began means another place in a view of another size.
#[test]
fn a_view_of_another_size_ends_a_drag() {
    let mut table = table();
    table.select(&["One"]);
    let start = grab(&mut table, Vec3::ZERO);
    drag_on(&mut table, start, 40.0);
    let before = table.text();
    let resize = |width, height| {
        let pixels = PixelSize::new(width, height).expect("a size");
        let size = ViewSize::new(pixels, 2.0).expect("a scale");
        Input::View { size }
    };
    // The app says the same size again, and nothing ends.
    table.hear(&[resize(1600, 1200)]);
    drag_on(&mut table, start, 80.0);
    assert_ne!(table.text(), before);
    let before = table.text();
    table.hear(&[resize(1000, 400)]);
    table.rounds(3);
    drag_on(&mut table, start, 120.0);
    assert_eq!(table.text(), before);
    table.hear(&[button(Button::Left, false)]);
    table.rest();
}

#[test]
fn the_pointer_is_never_trapped() {
    let mut table = table();
    table.select(&["One"]);
    let start = grab(&mut table, Vec3::ZERO);
    drag_on(&mut table, start, 40.0);
    let world = table.app.world_mut();
    assert!(!world.resource::<TransformGizmoSettings>().confine_cursor);
    let mut windows = world.query::<&CursorOptions>();
    for cursor in windows.iter(world) {
        assert_eq!(cursor.grab_mode, CursorGrabMode::None);
    }
}

#[test]
fn escape_leaves_undo_and_redo_as_they_were() {
    let mut table = table();
    an_agent_moves(&mut table, "Two");
    undo(&mut table);
    let redo = next_redo(&table);
    assert!(redo.is_some());
    table.select(&["One"]);
    let start = grab(&mut table, Vec3::ZERO);
    drag_on(&mut table, start, 80.0);
    assert_eq!(next_redo(&table), None);
    escape(&mut table);
    assert_eq!(next_redo(&table), redo);
    assert_eq!(table.steps(), 0);
}

#[test]
fn escape_takes_a_copy_away_and_selects_the_first_one_again() {
    for edits in [true, false] {
        let mut table = table();
        table.select(&["One"]);
        table.hear(&[shift(true)]);
        let start = grab(&mut table, Vec3::ZERO);
        drag_on(&mut table, start, 80.0);
        assert_ne!(table.selected(), ["One"]);
        if edits {
            an_agent_moves(&mut table, "Two");
        }
        escape(&mut table);
        assert_eq!(table.selected(), ["One"]);
        let count = table.text().matches("#One").count();
        assert_eq!(count, 1, "{}", table.text());
        assert_eq!(table.inner_place("One").translation, Vec3::ZERO);
    }
}

#[test]
fn the_others_go_on_when_one_of_them_is_deleted() {
    let mut table = table();
    table.select(&["One", "Two"]);
    let start = grab(&mut table, Vec3::X);
    drag_on(&mut table, start, 40.0);
    let before = x_of(&table, "Two");
    let remove = Edit::Remove {
        things: vec![table.thing("One")],
    };
    let command = Command::new(Author::Person, vec![remove]);
    let path = table.path.clone();
    let types = KnownTypes::of(table.app.world());
    let done = scene::edit(table.app.world_mut(), &path, |opened| {
        let done = opened.scene.run_knowing(&command, &types)?;
        Ok::<_, wrensmith_scene::CommandError>(((), split_done(done).1))
    });
    assert!(matches!(done, Some(Ok(()))));
    drag_on(&mut table, start, 120.0);
    let after = x_of(&table, "Two");
    assert!(after > before + 0.5, "{before} {after}");
    table.hear(&[button(Button::Left, false)]);
    table.rest();
}

/// A slow view hears much at once.
#[test]
fn inputs_that_come_together_count_in_their_order() {
    let mut table = table();
    table.select(&["One"]);
    let start = table.in_view(Vec3::ZERO) + Vec2::new(50.0, 0.0);
    let end = start + Vec2::new(80.0, 0.0);
    table.hear(&[
        to(Vec2::splat(5.0)),
        to(start),
        button(Button::Left, true),
        to(start + Vec2::new(10.0, 0.0)),
        to(end),
        button(Button::Left, false),
        to(Vec2::splat(5.0)),
    ]);
    assert_eq!(table.selected(), ["One"], "it was no click");
    let x = x_of(&table, "One");
    let there = table.in_view(Vec3::new(x, 0.0, 0.0)) + Vec2::new(50.0, 0.0);
    assert!(there.distance(end) < 1.5, "{there} is not at {end}");
    assert_eq!(table.steps(), 1);
    table.rest();
}

#[test]
fn a_button_that_goes_up_outside_ends_a_drag() {
    for released in [button(Button::Left, false), Input::AllReleased {}] {
        let mut table = table();
        table.select(&["One"]);
        let start = grab(&mut table, Vec3::ZERO);
        drag_on(&mut table, start, 40.0);
        table.hear(&[Input::PointerLeft {}]);
        table.hear(&[released]);
        let before = x_of(&table, "One");
        table.select(&["Two"]);
        let elsewhere = start + Vec2::new(-200.0, 100.0);
        table.hear(&[to(elsewhere), button(Button::Left, true)]);
        drag_on(&mut table, elsewhere, 20.0);
        table.hear(&[button(Button::Left, false)]);
        assert_eq!(x_of(&table, "One").to_bits(), before.to_bits());
        table.rest();
    }
}

#[test]
fn another_tool_ends_a_drag() {
    let mut table = table();
    table.select(&["One"]);
    let start = grab(&mut table, Vec3::ZERO);
    drag_on(&mut table, start, 40.0);
    let before = table.text();
    change(&mut table, &[ViewChange::Tool(HandleTool::Turn)]);
    drag_on(&mut table, start, 80.0);
    assert_eq!(table.text(), before);
    table.hear(&[button(Button::Left, false)]);
    table.rest();
}

#[test]
fn a_thing_stays_under_the_pointer_near_and_far_and_outside_the_view() {
    for (distance, width) in [(3.0, 700.0), (10.0, 700.0), (300.0, 700.0)] {
        let mut table = table();
        table.select(&["One"]);
        let place = |x, y, z| Position::new(x, y, z).expect("a place");
        let stand = CameraStand {
            at: place(0.0, distance * 0.5, distance),
            target: place(0.0, 0.0, 0.0),
        };
        move_camera(table.app.world_mut(), &CameraMove::Stand(stand)).expect("it moves");
        table.rest();
        let start = grab(&mut table, Vec3::ZERO);
        // The view is 800 wide, and the pointer goes far beyond both sides.
        for by in [100.0, width, 1500.0, -900.0, 60.0] {
            drag_on(&mut table, start, by);
            table.rounds(1);
            let there = table.place("One").translation();
            let there = table.in_view(there) + Vec2::new(50.0, 0.0);
            let wanted = start + Vec2::new(by, 0.0);
            let off = (there.x - wanted.x).abs();
            assert!(off < 3.0, "{distance} away: {there} is not at {wanted}");
        }
        table.hear(&[button(Button::Left, false)]);
        assert_eq!(table.steps(), 1);
        table.rest();
    }
}

/// Bevy moves the handles inside the view, and `dragged` does outside. At the border both have to say
/// the same.
#[test]
fn a_drag_goes_on_outside_as_bevy_does_inside() {
    let mut table = table();
    let place = |x, y, z| Position::new(x, y, z).expect("a place");
    let stand = CameraStand {
        at: place(4.0, 3.0, 6.0),
        target: place(0.0, 0.0, 0.0),
    };
    move_camera(table.app.world_mut(), &CameraMove::Stand(stand)).expect("it moves");
    table.rest();
    table.select(&["One"]);
    // On the arrow of X, on the ring of Y, and on the grey circle of each tool.
    let grabs = [
        (HandleTool::Move, Vec2::new(40.0, 17.0)),
        (HandleTool::Move, Vec2::new(0.0, 13.0)),
        (HandleTool::Turn, Vec2::new(0.0, 103.0)),
        (HandleTool::Scale, Vec2::new(40.0, 17.0)),
        (HandleTool::Scale, Vec2::new(3.0, 3.0)),
    ];
    let mut axes = Vec::new();
    for snaps in [false, true] {
        for (tool, from) in grabs {
            let tools = [
                ViewChange::Tool(tool),
                ViewChange::Snaps(snaps),
                ViewChange::Steps(SnapSteps::default()),
                ViewChange::Space(HandleSpace::World),
            ];
            change(&mut table, &tools);
            let middle = table.place("One").translation();
            let start = table.in_view(middle) + from;
            table.hear(&[to(start), button(Button::Left, true)]);
            let state = table.app.world().resource::<TransformGizmoState>();
            assert!(state.active, "{tool:?} at {from} holds nothing");
            axes.push((tool, state.axis));
            for by in [Vec2::new(60.0, 45.0), Vec2::new(-120.0, 80.0)] {
                table.hear(&[to(start + by)]);
                let world = table.app.world_mut();
                let mut views =
                    world.query_filtered::<(&Camera, &GlobalTransform), With<ViewCamera>>();
                let mut pivots = world.query_filtered::<&Transform, With<Pivot>>();
                let ours = dragged(
                    world.resource::<TransformGizmoState>(),
                    world.resource::<TransformGizmoSettings>(),
                    views.single(world).expect("a camera"),
                    start + by,
                );
                let ours = ours.expect("a place").to_matrix();
                let bevys = pivots.single(world).expect("handles").to_matrix();
                assert!(
                    ours.abs_diff_eq(bevys, 1e-4),
                    "{tool:?} {from} {snaps}: {ours} {bevys}"
                );
            }
            escape(&mut table);
        }
    }
    let kinds: std::collections::HashSet<_> = axes.iter().map(|axis| format!("{axis:?}")).collect();
    assert_eq!(kinds.len(), grabs.len(), "{kinds:?}");
}

#[test]
fn a_thing_stops_at_the_horizon() {
    let mut table = table();
    let place = |x, y, z| Position::new(x, y, z).expect("a place");
    let stand = CameraStand {
        at: place(0.5, 3.0, 9.0),
        target: place(0.0, 2.0, 0.0),
    };
    move_camera(table.app.world_mut(), &CameraMove::Stand(stand)).expect("it moves");
    table.rest();
    table.select(&["One"]);
    let middle = table.in_view(Vec3::ZERO);
    let along = (table.in_view(Vec3::NEG_Z * 0.1) - middle).normalize();
    // The arrow of Z comes to the eye.
    let start = middle - along * 40.0;
    table.hear(&[to(start), button(Button::Left, true)]);
    for step in 1..60_u8 {
        table.hear(&[to(start + along * f32::from(step) * 10.0)]);
        let z = table.place("One").translation().z;
        assert!(z <= 0.01, "it jumps to {z} at {step}");
    }
    table.hear(&[button(Button::Left, false)]);
    table.rest();
}

/// Turns something inside a parent, and returns its matrix before and after.
fn turn_inside(parent: Transform, by: f32) -> [bevy::math::Mat3A; 2] {
    let inner = thing("In", [0.0; 3], "");
    let Transform {
        rotation, scale, ..
    } = parent;
    let [x, y, z, w] = rotation.to_array();
    let holder = format!(
        "#Holder bevy_transform::components::transform::Transform {{ rotation: glam::Quat {{ \
         x: {x:?}, y: {y:?}, z: {z:?}, w: {w:?} }}, scale: glam::Vec3 {{ x: {:?}, y: {:?}, \
         z: {:?} }} }} bevy_ecs::hierarchy::Children [ {inner} ]",
        scale.x, scale.y, scale.z
    );
    let mut table = Table::with(&[camera(), holder], &["In"]);
    let before = table.place("In").affine().matrix3;
    let question = MoveThings {
        scene: table.path.clone(),
        things: vec![ThingNumber(table.thing("In").number())],
        by: ThingMove::Turn {
            axis: Position::new(0.0, 1.0, 0.0).expect("an axis"),
            degrees: Amount::new(by).expect("a number"),
        },
        space: HandleSpace::World,
        author: SceneAuthor::Person,
    };
    move_things(table.app.world_mut(), &question).expect("it turns");
    table.rounds(2);
    [before, table.place("In").affine().matrix3]
}

#[test]
fn a_thing_inside_a_mirror_turns_the_right_way() {
    let by = bevy::math::Mat3A::from_rotation_y(30_f32.to_radians());
    let mirrors = [
        Vec3::ONE,
        Vec3::splat(2.0),
        Vec3::new(-1.0, 1.0, 1.0),
        Vec3::new(1.0, -1.0, 1.0),
        Vec3::new(1.0, 1.0, -1.0),
        Vec3::new(-1.0, -1.0, 1.0),
        Vec3::NEG_ONE,
    ];
    for scale in mirrors {
        for turn in [Quat::IDENTITY, Quat::from_rotation_z(0.7)] {
            let parent = Transform::from_rotation(turn).with_scale(scale);
            let [before, after] = turn_inside(parent, 30.0);
            assert!(after.abs_diff_eq(by * before, 1e-3), "{scale} {turn}");
        }
    }
}

/// Inside something as flat as paper no place leads up, and the others still move.
#[test]
fn a_thing_that_has_nowhere_to_go_does_not_hold_up_the_others() {
    let flat = "#Flat bevy_transform::components::transform::Transform { \
                scale: glam::Vec3 { x: 1.0, y: 0.0, z: 1.0 } } \
                bevy_ecs::hierarchy::Children [ #In ";
    let inner = thing("In", [0.0; 3], "").replace("#In ", "");
    let things = [
        camera(),
        format!("{flat}{inner} ]"),
        thing("Other", [2.0, 0.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["In", "Other"]);
    let numbers = ["In", "Other"].map(|name| ThingNumber(table.thing(name).number()));
    let question = MoveThings {
        scene: table.path.clone(),
        things: numbers.to_vec(),
        by: ThingMove::Move(Position::new(0.0, 1.0, 0.0).expect("a way")),
        space: HandleSpace::World,
        author: SceneAuthor::Person,
    };
    move_things(table.app.world_mut(), &question).expect("one can move");
    table.rounds(2);
    assert_eq!(table.inner_place("In").translation, Vec3::ZERO);
    let other = table.inner_place("Other").translation;
    assert_eq!(other, Vec3::new(2.0, 1.0, 0.0));
    let text = table.text();
    assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
}

#[test]
fn the_view_rests_with_something_flat() {
    for scale in [Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0)] {
        let mut table = table();
        let question = MoveThings {
            scene: table.path.clone(),
            things: vec![ThingNumber(table.thing("One").number())],
            by: ThingMove::Scale(Position::new(scale.x, scale.y, scale.z).expect("a scale")),
            space: HandleSpace::World,
            author: SceneAuthor::Person,
        };
        move_things(table.app.world_mut(), &question).expect("it is flat");
        table.select(&["One"]);
        for tool in [HandleTool::Move, HandleTool::Turn, HandleTool::Scale] {
            for space in [HandleSpace::World, HandleSpace::Local] {
                let tools = [ViewChange::Tool(tool), ViewChange::Space(space)];
                change_view(table.app.world_mut(), &tools).expect("it changes");
                table.rest();
            }
        }
        let place = table.inner_place("One");
        assert!(near(place.translation, Vec3::ZERO, 1e-6), "{place:?}");
    }
}
