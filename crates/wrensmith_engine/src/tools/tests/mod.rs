// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod aims;
mod clicked;
mod drags;
mod games;
mod line_up;
mod preview;
mod through;

use bevy::app::App;
use bevy::asset::Assets;
use bevy::camera::Camera;
use bevy::camera::visibility::Visibility;
use bevy::color::Color;
use bevy::gizmos::transform_gizmo::{
    TransformGizmoAxis, TransformGizmoCamera, TransformGizmoFocus, TransformGizmoMeshMarker,
    TransformGizmoMode, TransformGizmoSettings, TransformGizmoState, VIEW_CIRCLE_MAJOR,
    VIEW_RING_MAJOR,
};
use bevy::gizmos_render::transform_gizmo_render::TransformGizmoRenderPlugin;
use bevy::math::{Quat, Vec2, Vec3};
use bevy::mesh::{Mesh, Mesh3d, MeshTag};
use bevy::pbr::StandardMaterial;
use bevy::prelude::Cuboid;
use bevy::transform::components::{GlobalTransform, Transform};
use wrensmith_link::message::{
    Amount, Button, CameraMove, CameraStand, HandleSpace, HandleTool, Key, NamedKey, Position,
    SnapSteps, ThingMove, ViewChange,
};

use crate::questions::{change_view, move_camera};
use crate::show::{AXES, tag};
use crate::tools::table::{Table, button, camera, key, shift, thing, to};
use crate::tools::{darker, lighter};

/// Two cubes, and one inside a thing that is turned and moved.
fn table() -> Table {
    table_and(&[])
}

/// The same with more things.
fn table_and(others: &[String]) -> Table {
    let turned = "bevy_transform::components::transform::Transform { rotation: glam::Quat {                   x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }, translation: glam::Vec3 {                   x: 0.0, y: -2.0, z: 0.0 } }";
    let inner = thing("Inner", [0.0, 0.0, 2.0], "");
    let holder = format!("#Holder {turned} bevy_ecs::hierarchy::Children [ {inner} ]");
    let mut things = vec![
        camera(),
        thing("One", [0.0; 3], ""),
        thing("Two", [2.0, 0.0, 0.0], ""),
        holder,
    ];
    things.extend_from_slice(others);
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
    table.undo();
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
    assert_ne!(table.place("One").translation(), Vec3::ZERO);
    table.hear(&[key(Key::Named(NamedKey::Escape), true)]);
    assert_eq!(table.text(), before);
    table.hear(&[to(start + Vec2::new(120.0, 0.0))]);
    table.hear(&[button(Button::Left, false)]);
    assert_eq!(table.text(), before, "the button was still down");
    assert_eq!(table.place("One").translation(), Vec3::ZERO);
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
    table.undo();
    assert_eq!(table.text(), before);
}

#[test]
fn several_things_turn_around_their_middle() {
    let mut table = table();
    let things = ["One", "Two"].map(|name| table.thing(name));
    let quarter = ThingMove::Turn {
        axis: Position::new(0.0, 1.0, 0.0).expect("an axis"),
        degrees: Amount::new(90.0).expect("a number"),
    };
    table.moves(&things, quarter, HandleSpace::World);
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
    let things = ["Holder", "Inner"].map(|name| table.thing(name));
    let before = table.place("Inner").translation();
    let right = ThingMove::Move(Position::new(1.0, 0.0, 0.0).expect("a way"));
    table.moves(&things, right, HandleSpace::World);
    let after = table.place("Inner").translation();
    assert!(near(after, before + Vec3::X, 1e-4), "{before} {after}");
}

#[test]
fn everything_at_once_moves() {
    let listed = thing("Listed", [4.0, 0.0, 0.0], "");
    let list = format!("bevy_ecs::hierarchy::Children [ {listed} ]");
    let mut table = table_and(&[list]);
    let all = table.document().all_things();
    // One of them is a list of others, which has no place.
    assert!(all.len() > 5, "{all:?}");
    let text_of_listed = |table: &Table| {
        let document = table.document();
        let mut things = all.iter().filter_map(|thing| document.thing(*thing));
        let listed = things.find(|thing| {
            let name = thing.name();
            name.is_some_and(|name| name.raw() == "Listed")
        });
        let parts = listed.expect("it is there");
        let parts = parts.parts().map(|part| part.text().raw().to_owned());
        parts.collect::<Vec<_>>()
    };
    let text = text_of_listed(&table);
    let before = ["One", "Inner"].map(|name| table.place(name).translation());
    let up = ThingMove::Move(Position::new(0.0, 1.0, 0.0).expect("a way"));
    table.moves(&all, up, HandleSpace::World);
    let after = ["One", "Inner"].map(|name| table.place(name).translation());
    for (before, after) in before.into_iter().zip(after) {
        assert!(near(after, before + Vec3::Y, 1e-4), "{before} {after}");
    }
    // It stands in something without a place, so a way in the world means nothing for it.
    assert_eq!(text_of_listed(&table), text);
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

/// Returns where the grey ring or the grey circle is drawn.
fn grey_ring(app: &mut App, mode: TransformGizmoMode) -> GlobalTransform {
    let world = app.world_mut();
    let mut meshes = world.query::<(&TransformGizmoMeshMarker, &GlobalTransform)>();
    let is_it = |mesh: &TransformGizmoMeshMarker| {
        mesh.axis == TransformGizmoAxis::View && mesh.mode == mode
    };
    let mut found = meshes.iter(world).filter(|(mesh, _)| is_it(mesh));
    *found.next().expect("a grey ring").1
}

#[test]
fn the_grey_rings_are_grabbed_where_they_are_seen() {
    let mut table = table();
    let place = |x, y, z| Position::new(x, y, z).expect("a place");
    let stand = CameraStand {
        at: place(5.0, 4.0, 6.0),
        target: place(0.0, 0.0, 0.0),
    };
    move_camera(table.app.world_mut(), &CameraMove::Stand(stand)).expect("it moves");
    table.rest();
    let rings = [
        (
            HandleTool::Move,
            TransformGizmoMode::Translate,
            VIEW_CIRCLE_MAJOR,
        ),
        (
            HandleTool::Turn,
            TransformGizmoMode::Rotate,
            VIEW_RING_MAJOR,
        ),
    ];
    // The holder is turned, so its own axes are others than those of the world.
    table.select(&["Holder"]);
    for (tool, mode, radius) in rings {
        for space in [HandleSpace::World, HandleSpace::Local] {
            change(
                &mut table,
                &[ViewChange::Tool(tool), ViewChange::Space(space)],
            );
            let ring = grey_ring(&mut table.app, mode);
            for step in 0..8_u8 {
                let angle = f32::from(step) * std::f32::consts::FRAC_PI_4 + 0.2;
                let on_ring = Vec3::new(angle.cos(), 0.0, angle.sin()) * radius;
                let at = table.in_view(ring.transform_point(on_ring));
                table.hear(&[to(at)]);
                table.rounds(1);
                let state = table.app.world().resource::<TransformGizmoState>();
                let hovered = state.hovered_axis;
                let is_grey = hovered == Some(TransformGizmoAxis::View);
                assert!(is_grey, "{tool:?} {space:?} {step}: {hovered:?}");
            }
        }
    }
    table.rest();
}

/// The handles of the tool are the ones in the view, and the one below the pointer is lighter.
#[test]
fn a_handle_shows_what_it_does() {
    let mut table = table();
    let looks = |table: &mut Table| {
        let world = table.app.world_mut();
        let mut handles = world.query::<(&TransformGizmoMeshMarker, &Visibility, &MeshTag)>();
        let seen = handles
            .iter(world)
            .filter(|(_, visibility, _)| **visibility != Visibility::Hidden);
        let mut seen: Vec<_> = seen
            .map(|(handle, _, look)| (format!("{:?}", handle.axis), handle.mode, look.value))
            .collect();
        seen.sort_by(|one, other| one.0.cmp(&other.0));
        seen.dedup();
        seen
    };
    let look = |colour: Color| tag(colour).value;
    let [x, y, _] = AXES;
    table.select(&["One"]);
    let middle = table.place("One").translation();
    let at_x = table.in_view(middle) + Vec2::new(50.0, 0.0);
    for (tool, mode) in [
        (HandleTool::Turn, TransformGizmoMode::Rotate),
        (HandleTool::Scale, TransformGizmoMode::Scale),
        (HandleTool::Move, TransformGizmoMode::Translate),
    ] {
        change(&mut table, &[ViewChange::Tool(tool)]);
        table.rounds(1);
        let seen = looks(&mut table);
        assert_eq!(seen.len(), 4, "{seen:?}");
        assert!(seen.iter().all(|(_, of, _)| *of == mode), "{seen:?}");
        assert_eq!([seen[1].2, seen[2].2], [look(x), look(y)]);
    }
    table.hear(&[to(at_x)]);
    table.rounds(2);
    let seen = looks(&mut table);
    assert_eq!([seen[1].2, seen[2].2], [look(lighter(x)), look(y)]);
    table.hear(&[button(Button::Left, true)]);
    table.rounds(2);
    let seen = looks(&mut table);
    assert_eq!([seen[1].2, seen[2].2], [look(lighter(x)), look(darker(y))]);
}

/// When this fails, Bevy turns the grey rings to the camera, and `face_eye` can go.
#[test]
fn bevy_leaves_the_grey_rings_flat() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<TransformGizmoSettings>()
        .init_resource::<TransformGizmoState>()
        .add_plugins(TransformGizmoRenderPlugin);
    let eye = Transform::from_xyz(5.0, 4.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y);
    let eye = (
        Camera::default(),
        TransformGizmoCamera,
        eye,
        GlobalTransform::from(eye),
    );
    app.world_mut().spawn(eye);
    app.world_mut()
        .spawn((TransformGizmoFocus, Transform::default()));
    app.update();
    for mode in [TransformGizmoMode::Translate, TransformGizmoMode::Rotate] {
        let ring = grey_ring(&mut app, mode);
        assert!(ring.scale().x > 0.1, "Bevy placed nothing: {ring:?}");
        let across = ring.up().as_vec3();
        assert!(near(across, Vec3::Y, 1e-4), "{mode:?} looks along {across}");
    }
}

/// The cubes are one unit large, and have their place in the middle.
#[test]
fn things_fall_onto_what_is_below_them() {
    let things = [
        camera(),
        thing("One", [0.0; 3], ""),
        thing("Lamp", [0.0, 7.0, 0.0], ""),
        thing("Three", [10.0, 9.0, 0.0], ""),
        thing("Four", [10.4, 5.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["One", "Three", "Four"]);
    let mut falls = |names: &[&str]| -> Vec<f32> {
        let things: Vec<_> = names.iter().map(|name| table.thing(name)).collect();
        table.moves(&things, ThingMove::ToTheGround {}, HandleSpace::World);
        let heights = names.iter().map(|name| table.place(name).translation().y);
        heights.collect()
    };
    let near = |heights: Vec<f32>, wanted: &[f32]| {
        let all = heights.iter().zip(wanted);
        assert_eq!(all.clone().count(), wanted.len());
        assert!(
            all.clone().all(|(one, other)| (one - other).abs() < 1e-4),
            "{heights:?}"
        );
    };
    near(falls(&["Four", "Three"]), &[0.5, 1.5]);
    near(falls(&["Four", "Three"]), &[0.5, 1.5]);
    near(falls(&["Lamp"]), &[0.5]);
    near(falls(&["One"]), &[0.5]);
    // What stands on the ground already is no step.
    assert_eq!(table.steps(), 3);
}

/// Gives a thing the form of these boxes, each with its size and its middle.
fn built(table: &mut Table, name: &str, boxes: &[(Vec3, Vec3)]) {
    let boxes = boxes.iter().map(|(size, middle)| {
        let form = Mesh::from(Cuboid::from_size(*size));
        form.transformed_by(Transform::from_translation(*middle))
    });
    let form = boxes.reduce(|mut all, one| {
        all.merge(&one).expect("both are boxes");
        all
    });
    let world = table.app.world_mut();
    let form = world
        .resource_mut::<Assets<Mesh>>()
        .add(form.expect("a box"));
    let entity = table.entity(table.thing(name));
    table
        .app
        .world_mut()
        .entity_mut(entity)
        .insert(Mesh3d(form));
}

/// The cube of the template stands on its ground where the view looks at first.
#[test]
fn something_new_stands_on_what_is_there() {
    let names = ["Cube", "Floor", "Roof", "Tower", "Lower", "Upper"];
    let things = [
        camera(),
        thing("Cube", [0.0, 0.5, 0.0], ""),
        thing("Floor", [10.0, -2.5, 0.0], ""),
        thing("Roof", [20.0, 3.0, 0.0], ""),
        thing("Tower", [30.0, 0.0, 0.0], ""),
        thing("Lower", [40.0, 0.5, 0.0], ""),
        thing("Upper", [40.0, 1.5, 0.0], ""),
    ];
    let mut table = Table::with(&things, &names);
    let high = (Vec3::new(1.0, 40.0, 1.0), Vec3::new(0.0, 20.0, 0.0));
    built(&mut table, "Tower", &[high]);
    table.rounds(3);
    let mut height =
        |x: f32| crate::tools::ground_at(table.app.world_mut(), Vec3::new(x, 0.0, 0.0), 5.0);
    let near =
        |height: Option<f32>, wanted: f32| height.is_some_and(|it| (it - wanted).abs() < 1e-3);
    assert!(near(height(0.0), 1.0));
    assert!(near(height(0.4), 1.0));
    assert!(near(height(10.0), -2.0));
    assert!(near(height(20.0), 3.5), "a roof seen from above");
    assert!(near(height(40.0), 2.0), "the third thing in one place");
    // Nothing is there, or its top is out of sight.
    assert_eq!([5.0, 30.0].map(height), [None; 2]);
}

/// What is above the feet of a thing is no ground, unless it stands in it.
#[test]
fn nothing_goes_up_onto_what_stands_over_it() {
    let names = ["Floor", "Table", "Chair", "House", "Bed", "Deep"];
    let things = [
        camera(),
        thing("Floor", [0.0, -0.5, 0.0], ""),
        thing("Table", [0.0; 3], ""),
        thing("Chair", [0.0, 0.55, 0.0], ""),
        thing("House", [20.0, 0.0, 0.0], ""),
        thing("Bed", [20.0, 0.7, 0.0], ""),
        thing("Deep", [10.0, 0.1, 0.0], ""),
    ];
    let mut table = Table::with(&things, &names);
    let leg = |x: f32, z: f32| (Vec3::new(0.1, 0.7, 0.1), Vec3::new(x, 0.35, z));
    built(
        &mut table,
        "Floor",
        &[(Vec3::new(60.0, 1.0, 60.0), Vec3::ZERO)],
    );
    built(
        &mut table,
        "Table",
        &[
            (Vec3::new(2.0, 0.1, 2.0), Vec3::new(0.0, 0.75, 0.0)),
            leg(0.9, 0.9),
            leg(-0.9, -0.9),
        ],
    );
    built(
        &mut table,
        "House",
        &[
            (Vec3::new(6.0, 0.1, 6.0), Vec3::new(0.0, 0.05, 0.0)),
            (Vec3::new(6.0, 0.1, 6.0), Vec3::new(0.0, 3.0, 0.0)),
        ],
    );
    table.rounds(3);
    for (name, wanted) in [("Chair", 0.5), ("House", 0.0), ("Deep", 0.5)] {
        let thing = table.thing(name);
        table.moves(&[thing], ThingMove::ToTheGround {}, HandleSpace::World);
        let height = table.place(name).translation().y;
        assert!((height - wanted).abs() < 1e-3, "{name} is at {height}");
    }
}
