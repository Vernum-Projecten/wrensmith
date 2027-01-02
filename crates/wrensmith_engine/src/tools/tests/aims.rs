// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A camera or a light that goes to where the view looks from, and the camera that the game starts with.

use bevy::asset::Handle;
use bevy::camera::{Camera, RenderTarget, Viewport};
use bevy::math::Vec3;
use bevy::window::WindowRef;
use wrensmith_link::message::{
    Aims, Amount, CameraMove, DrawsIn, FindPlaces, HandleSpace, NamedThing, Refusal, Text,
    ThingMove, ThingNumber, ViewSide,
};
use wrensmith_scene::Edit;

use crate::questions::{find_places, move_camera};
use crate::select;
use crate::tools::table::{Table, thing};

const CAMERA: &str = "bevy_camera::components::Camera3d";
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

fn look_from(table: &mut Table, to: &CameraMove) {
    move_camera(table.app.world_mut(), to).expect("it moves");
    table.rest();
}

fn turned_view(table: &mut Table) {
    let by = |by| Amount::new(by).expect("a number");
    let (right, up) = (by(40.0), by(25.0));
    look_from(table, &CameraMove::Orbit { right, up });
}

/// Puts a thing where the view looks from, and returns how far its place and its direction are from those of the view.
fn put(table: &mut Table, name: &str) -> (f32, f32) {
    let thing = table.thing(name);
    table.moves(&[thing], ThingMove::ToTheView {}, HandleSpace::World);
    let (eye, place) = (table.eye(), table.place(name));
    (
        place.translation().distance(eye.translation),
        place.forward().angle_between(*eye.forward()),
    )
}

/// The scene says it as a person wrote it: with one camera inside things that are moved, turned and scaled unevenly.
#[test]
fn a_camera_goes_to_where_the_view_looks_from_also_inside_other_things() {
    let first = format!("{CAMERA} {}", thing("First", [0.0, 0.0, 10.0], ""));
    let inner = format!("{CAMERA} {}", thing("Inner", [1.0, 2.0, 3.0], ""));
    let holder = format!(
        "#Holder {TRANSFORM} {{ translation: glam::Vec3 {{ x: 3.0, y: -2.0 }}, \
         rotation: glam::Quat {{ x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }}, \
         scale: glam::Vec3 {{ x: 1.0, y: 2.0, z: 4.0 }} }} bevy_ecs::hierarchy::Children [ {inner} ]"
    );
    let mirrored = format!("{CAMERA} {}", thing("Mirrored", [1.0, 2.0, 3.0], ""));
    let mirror = format!(
        "#Mirror {TRANSFORM} {{ translation: glam::Vec3 {{ x: 3.0 }}, \
         scale: glam::Vec3 {{ x: -1.0, y: 1.0, z: 1.0 }} }} bevy_ecs::hierarchy::Children [ {mirrored} ]"
    );
    let mut table = Table::with(&[first, holder, mirror], &[]);
    turned_view(&mut table);
    let before = table.text();
    for name in ["First", "Inner", "Mirrored"] {
        let (far, turned) = put(&mut table, name);
        assert!(far < 1e-3 && turned < 2e-3, "{name}: {far} {turned}");
        assert_eq!(table.inner_place(name).scale, Vec3::ONE);
        assert_eq!(table.steps(), 1);
        table.undo();
        assert_eq!(table.text(), before);
    }
}

/// A straight side shows no depth, so the place follows from how much of the scene is in sight.
#[test]
fn from_a_straight_side_a_camera_sees_as_much_from_top_to_bottom() {
    let lens = "bevy_camera::projection::Projection::Perspective( \
         bevy_camera::projection::PerspectiveProjection { fov: 1.5707964 })";
    let camera = format!("{CAMERA} {lens} {}", thing("Camera", [0.0, 0.0, 10.0], ""));
    let mut table = Table::with(&[camera], &[]);
    look_from(&mut table, &CameraMove::Side(ViewSide::Top));
    let look = table.look();
    put(&mut table, "Camera");
    let place = table.place("Camera");
    // With an angle of 90 degrees, half of the height is as far away.
    let at = look.target + Vec3::Y * look.height / 2.0;
    assert!(place.translation().abs_diff_eq(at, 1e-2), "{place:?}");
    assert!(place.forward().angle_between(Vec3::NEG_Y) < 2e-3);
}

#[test]
fn in_a_flat_scene_a_camera_keeps_its_depth_and_its_turn() {
    let camera = format!(
        "bevy_camera::components::Camera2d {}",
        thing("Camera", [5.0, 6.0, 7.0], "")
    );
    let mut table = Table::with(&[camera, thing("Box", [90.0, 40.0, 0.0], "")], &["Box"]);
    table.select(&["Box"]);
    look_from(&mut table, &CameraMove::Selection);
    put(&mut table, "Camera");
    let place = table.inner_place("Camera");
    let at = Vec3::new(90.0, 40.0, 7.0);
    assert!(place.translation.abs_diff_eq(at, 1e-3), "{place:?}");
    assert!(!table.text().contains("rotation"));
}

/// Neither the camera nor what it is in has a place, so the app gives it to both.
#[test]
fn a_camera_without_a_transform_gets_one() {
    let first = format!("{CAMERA} {}", thing("First", [0.0, 0.0, 10.0], ""));
    let holder = format!("#Holder bevy_ecs::hierarchy::Children [ {CAMERA} #Bare ]");
    let mut table = Table::with(&[first, holder], &[]);
    turned_view(&mut table);
    let number = |table: &Table, name| ThingNumber(table.thing(name).number());
    let bare = number(&table, "Bare");
    let mut question = FindPlaces {
        scene: table.path.clone(),
        version: table.held.version,
        things: vec![bare],
        by: ThingMove::ToTheView {},
        space: HandleSpace::World,
    };
    let found = find_places(table.app.world_mut(), &question).expect("a place");
    assert_eq!(found.without_transform, [number(&table, "Holder")]);
    let (eye, place) = (table.eye(), &found.places[0]);
    let at = Vec3::from(place.translation.expect("a place"));
    assert!(at.abs_diff_eq(eye.translation, 1e-3), "{at}");
    assert!(place.rotation.is_some());

    // All of them would stand in one place.
    question.things.push(number(&table, "First"));
    let several = find_places(table.app.world_mut(), &question);
    assert_eq!(several.err(), Some(Refusal::NotUnderstood));
}

fn aims(things: &[String]) -> (Table, Aims) {
    let mut table = Table::with(things, &[]);
    let path = table.path.clone();
    let aims = select::aims_of(table.app.world_mut(), &path).expect("the cameras");
    (table, aims)
}

fn camera(name: &str, values: &str) -> String {
    format!("#{name} {CAMERA} bevy_camera::camera::Camera {{ {values} }}")
}

/// The view switches every camera of a scene off, and the file still says which one is on.
#[test]
fn the_game_starts_with_the_lowest_camera_that_is_on_and_draws_in_the_window() {
    let (mut table, found) = aims(&[
        camera("Map", "order: 1"),
        camera("Off", "is_active: false, order: -5"),
        camera("Player", ""),
        "#Lamp bevy_light::spot_light::SpotLight".to_owned(),
        "#Bulb bevy_light::point_light::PointLight".to_owned(),
    ]);
    let number = |table: &Table, name| ThingNumber(table.thing(name).number());
    assert_eq!(found.first, Some(number(&table, "Player")));
    assert!(found.same_order.is_none() && !found.all_off);
    let of = |name| {
        let camera = found
            .cameras
            .iter()
            .find(|it| it.thing == number(&table, name));
        camera.map(|it| {
            let thing = |of: &Option<NamedThing>| of.as_ref().map(|it| it.thing);
            (it.is_on, thing(&it.over), thing(&it.under))
        })
    };
    let (map, player) = (number(&table, "Map"), number(&table, "Player"));
    assert_eq!(of("Map"), Some((true, Some(player), None)));
    assert_eq!(of("Player"), Some((true, None, Some(map))));
    assert_eq!(of("Off"), Some((false, None, None)));
    assert_eq!(found.lights, [number(&table, "Lamp")]);

    let edits = ["Player", "Map"].map(|name| Edit::SetValue {
        things: vec![table.thing(name)],
        part: "bevy_camera::camera::Camera".to_owned(),
        field: "is_active".parse().expect("a field"),
        value: "false".to_owned(),
    });
    table.edits(edits.into());
    table.rounds(2);
    let path = table.path.clone();
    let found = select::aims_of(table.app.world_mut(), &path).expect("the cameras");
    assert!(found.first.is_none() && found.all_off, "{found:?}");
    table.undo();
    let found = select::aims_of(table.app.world_mut(), &path).expect("the cameras");
    assert_eq!(found.first, Some(number(&table, "Player")));
}

/// Bevy says itself that nobody knows which one is on top then.
#[test]
fn two_cameras_of_the_same_order_are_named() {
    let (table, found) = aims(&[
        camera("One", "order: 2"),
        camera("Other", "order: 2"),
        camera("Top", "order: 7"),
    ]);
    assert_eq!(found.first, None);
    let same = found.same_order.expect("two of them");
    let named = |name: &str| NamedThing {
        thing: ThingNumber(table.thing(name).number()),
        name: Some(Text::shortened(name)),
    };
    assert_eq!(same, ["One", "Other"].map(named));

    let (table, found) = aims(&[
        camera("Low", ""),
        camera("A", "order: 3"),
        camera("B", "order: 3"),
    ]);
    assert_eq!(found.first, Some(ThingNumber(table.thing("Low").number())));
    assert!(found.same_order.is_some());
}

/// Two players beside each other have a part of the window each.
#[test]
fn cameras_with_a_part_of_the_window_each_draw_over_nothing() {
    let (mut table, found) = aims(&[camera("Left", ""), camera("Right", "")]);
    assert!(found.same_order.is_some());
    let right = table.entity(table.thing("Right"));
    let world = table.app.world_mut();
    let mut camera = world.get_mut::<Camera>(right).expect("a camera");
    camera.viewport = Some(Viewport::default());
    let path = table.path.clone();
    let found = select::aims_of(table.app.world_mut(), &path).expect("the cameras");
    assert_eq!((found.same_order, found.all_off), (None, false));
    let draws: Vec<_> = found.cameras.iter().map(|it| it.draws).collect();
    assert_eq!(draws, [DrawsIn::Window, DrawsIn::PartOfWindow]);
    assert!(found.cameras.iter().all(|it| it.under.is_none()));
}

#[test]
fn a_camera_for_a_picture_or_another_window_is_not_the_first_one() {
    let (mut table, _) = aims(&[camera("Mirror", "order: -1"), camera("Player", "")]);
    let (mirror, player) = (table.thing("Mirror"), table.thing("Player"));
    let (entity, path) = (table.entity(mirror), table.path.clone());
    let window = table.app.world_mut().spawn_empty().id();
    let (here, elsewhere) = (DrawsIn::Window, DrawsIn::Elsewhere);
    for (target, first, draws) in [
        (RenderTarget::Window(WindowRef::Primary), mirror, here),
        (
            RenderTarget::Window(WindowRef::Entity(window)),
            player,
            elsewhere,
        ),
        (
            RenderTarget::Image(Handle::default().into()),
            player,
            elsewhere,
        ),
    ] {
        table.app.world_mut().entity_mut(entity).insert(target);
        let found = select::aims_of(table.app.world_mut(), &path).expect("the cameras");
        assert_eq!(found.first, Some(ThingNumber(first.number())));
        let number = ThingNumber(mirror.number());
        let mirror = found.cameras.iter().find(|it| it.thing == number);
        assert_eq!(mirror.map(|it| it.draws), Some(draws));
    }
}

/// A scene that stands in another one often has no camera, and a component of the game can switch one on.
#[test]
fn nothing_is_said_about_cameras_when_the_game_can_bring_one() {
    let off = camera("Off", "is_active: false");
    for (things, says) in [
        (vec![off.clone()], true),
        (vec!["#House".to_owned()], false),
        (vec![off.clone(), "#Rules village::Rules".to_owned()], false),
        (vec![off.clone(), "#Town :\"town.bsn\"".to_owned()], false),
    ] {
        let (_, found) = aims(&things);
        assert_eq!(found.all_off, says, "{things:?}");
    }
}
