// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::app::First;
use bevy::asset::{AssetId, Assets};
use bevy::camera::{Camera, OrthographicProjection, Projection};
use bevy::color::color_difference::EuclideanDistance as _;
use bevy::color::{Color, ColorToComponents as _, LinearRgba, Oklaba};
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::image::Image;
use bevy::light::GeneratedEnvironmentMapLight;
use bevy::math::{Mat3, UVec2, Vec3};
use bevy::mesh::Mesh3d;
use bevy::pbr::wireframe::WireframeConfig;
use bevy::pbr::{AtmosphereSettings, StandardMaterial};
use bevy::render::RenderApp;
use bevy::transform::components::Transform;
use wrensmith_link::message::{HelperKind, HideAndLock, Refusal, Shading, ThingNumber, ViewChange};
use wrensmith_scene::Edit;

use super::sample::{Samples, go_on};
use super::{AXES, Shown};
use crate::desk;
use crate::pace::tests::round;
use crate::questions::change_view;
use crate::scene::Files;
use crate::select::HiddenOrLocked;
use crate::tools::table::{Held, Table, camera, thing};
use crate::tools::{darker, lighter};
use crate::view::ViewCamera;

fn table() -> Table {
    Table::with(&[camera(), thing("Box", [0.0; 3], "")], &["Box"])
}

fn unlit(table: &Table, of: &bevy::asset::Handle<StandardMaterial>) -> bool {
    let materials = table.app.world().resource::<Assets<StandardMaterial>>();
    materials.get(of).expect("a material").unlit
}

#[test]
fn a_view_without_light_gives_each_material_its_light_back() {
    let mut table = table();
    let add = |table: &mut Table, unlit| {
        let materials = table
            .app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>();
        materials.into_inner().add(StandardMaterial {
            unlit,
            ..StandardMaterial::default()
        })
    };
    let (lit, glowing) = (add(&mut table, false), add(&mut table, true));
    table.rest();
    let shade = |table: &mut Table, shading| {
        change_view(table.app.world_mut(), &[ViewChange::Shading(shading)]).expect("it changes");
        table.rest();
    };
    shade(&mut table, Shading::Unlit);
    assert!(unlit(&table, &lit) && unlit(&table, &glowing));
    // A model that is loaded meanwhile looks like the others.
    let later = add(&mut table, false);
    table.rest();
    assert!(unlit(&table, &later));
    shade(&mut table, Shading::Lit);
    assert!(!unlit(&table, &lit) && !unlit(&table, &later));
    assert!(unlit(&table, &glowing), "it never had light");
}

#[test]
fn a_card_without_edges_says_so() {
    let mut table = table();
    let wire = [ViewChange::Shading(Shading::Wireframe)];
    table.app.world_mut().resource_mut::<Shown>().has_wireframe = false;
    let refused = change_view(table.app.world_mut(), &wire);
    assert_eq!(refused, Err(Refusal::NotOnThisCard));
    table.app.world_mut().resource_mut::<Shown>().has_wireframe = true;
    change_view(table.app.world_mut(), &wire).expect("it can");
    table.rounds(2);
    assert!(table.app.world().resource::<WireframeConfig>().global);
    table.rest();
}

#[test]
fn each_helper_that_changes_is_drawn_and_then_the_view_rests() {
    let mut table = table();
    table.select(&["Box"]);
    table.rest();
    for kind in [
        HelperKind::Grid,
        HelperKind::Lights,
        HelperKind::Cameras,
        HelperKind::Empty,
    ] {
        for shown in [false, true] {
            let change = ViewChange::Helper { kind, shown };
            change_view(table.app.world_mut(), &[change]).expect("it changes");
            assert!(round(&mut table.app), "{kind:?} is not drawn");
            table.rest();
        }
    }
    let unknown = ViewChange::Shading(Shading::Unknown);
    let refused = change_view(table.app.world_mut(), &[unknown]);
    assert_eq!(refused, Err(Refusal::NotUnderstood));
}

/// Returns a colour as somebody sees it who lacks one kind of cone, by Machado, Oliveira and
/// Fernandes (2009), <https://doi.org/10.1109/TVCG.2009.113>.
fn seen(color: Color, by: Mat3) -> Oklaba {
    let color = by.transpose() * color.to_linear().to_vec3();
    let color = color.clamp(Vec3::ZERO, Vec3::ONE);
    LinearRgba::rgb(color.x, color.y, color.z).into()
}

#[test]
fn everybody_can_tell_the_axes_apart() {
    // Without the cones for red, for green and for blue. A row for each colour that comes out.
    let eyes = [
        [
            [0.152_286, 1.052_583, -0.204_868],
            [0.114_503, 0.786_281, 0.099_216],
            [-0.003_882, -0.048_116, 1.051_998],
        ],
        [
            [0.367_322, 0.860_646, -0.227_968],
            [0.280_085, 0.672_501, 0.047_413],
            [-0.011_82, 0.042_94, 0.968_881],
        ],
        [
            [1.255_528, -0.076_749, -0.178_779],
            [-0.078_411, 0.930_809, 0.147_602],
            [0.004_733, 0.691_367, 0.303_9],
        ],
    ];
    let [x, y, z] = AXES;
    for eye in eyes {
        let eye = Mat3::from_cols_array_2d(&eye);
        let plain = [(x, y), (x, z), (y, z)];
        // The handle that is dragged, beside the others.
        let dragged = [(x, y), (x, z), (y, x), (y, z), (z, x), (z, y)];
        let dragged = dragged.map(|(one, other)| (lighter(one), darker(other)));
        for (one, other) in plain.into_iter().chain(dragged) {
            let apart = seen(one, eye).distance(&seen(other, eye));
            assert!(apart > 0.2, "{one:?} and {other:?}: {apart}");
        }
    }
}

/// A view at rest in which the first pictures of the tools are about to be drawn.
fn before_the_samples() -> Table {
    let mut table = table();
    assert!(table.app.get_sub_app(RenderApp).is_none(), "nothing draws");
    table.app.add_systems(First, go_on);
    table.rest();
    table.app.insert_resource(Samples::new());
    table
}

fn draws_samples(table: &Table) -> bool {
    table.app.world().resource::<Samples>().are_drawn()
}

/// Whatever Bevy asks the graphics card for while a sample is drawn counts as a part of the sample.
#[test]
fn nothing_new_shows_beside_a_sample() {
    type Change = fn(&mut World);
    let changes: [(&str, Change); 6] = [
        ("another scene", |world| {
            Held::new("#Thing").show(world, &desk::scene());
        }),
        ("the camera moves", |world| {
            let mut eyes = world.query_filtered::<&mut Transform, With<ViewCamera>>();
            eyes.single_mut(world).expect("a camera").translation.x += 1.0;
        }),
        ("another lens", |world| {
            let mut eyes = world.query_filtered::<&mut Projection, With<ViewCamera>>();
            let straight = OrthographicProjection::default_3d();
            *eyes.single_mut(world).expect("a camera") = Projection::Orthographic(straight);
        }),
        ("a thing moves", |world| {
            let mut boxes = world.query_filtered::<&mut Transform, With<Mesh3d>>();
            for mut place in boxes.iter_mut(world) {
                place.translation.x += 1.0;
            }
        }),
        ("a material comes", |world| {
            let materials = world.resource_mut::<Assets<StandardMaterial>>();
            materials.into_inner().add(StandardMaterial::default());
        }),
        ("another look", |world| {
            let shading = ViewChange::Shading(Shading::Unlit);
            change_view(world, &[shading]).expect("it changes");
        }),
    ];
    for (what, change) in changes {
        let mut table = before_the_samples();
        table.rounds(1);
        assert!(draws_samples(&table), "{what}: the view rests");
        change(table.app.world_mut());
        table.rounds(1);
        assert!(!draws_samples(&table), "{what}");
        let comes_back = (0..100).any(|_| {
            table.rounds(1);
            draws_samples(&table)
        });
        assert!(comes_back, "{what}: the view rests again");
    }
}

/// The cameras of the tools start to draw for it, and that must not stop it again.
#[test]
fn each_sample_comes_to_its_end() {
    let mut table = before_the_samples();
    table.rounds(1);
    assert!(draws_samples(&table));
    let world = table.app.world_mut();
    let mut cameras = world.query_filtered::<&Camera, With<super::Helper>>();
    let active = cameras.iter(world).filter(|camera| camera.is_active);
    assert_eq!(active.count(), 2, "the line and the handles");
    let seen = (0..10).filter(|_| {
        table.rounds(1);
        draws_samples(&table)
    });
    assert!((1..10).contains(&seen.count()), "it takes a few rounds");
    table.rest();
    assert!(!draws_samples(&table));
}

/// A mesh can be there long before the material that it names.
#[test]
fn a_sample_waits_for_every_file_of_the_scene() {
    let mut table = before_the_samples();
    let waits = Arc::new(AtomicBool::new(true));
    let answer = Arc::clone(&waits);
    let files = table.app.world().resource::<Files>().clone();
    let answer = Arc::new(move || answer.load(Ordering::Relaxed));
    files.loading().ask_whether_it_waits(answer);
    table.rounds(3);
    assert!(!draws_samples(&table), "a file is not there");
    waits.store(false, Ordering::Relaxed);
    table.rounds(1);
    assert!(draws_samples(&table));
}

const SETTINGS: &str = "bevy_pbr::atmosphere::AtmosphereSettings";
const SKY_LIGHT: &str = "bevy_light::probe::AtmosphereEnvironmentMapLight";

/// A camera of the scene that shows a sky which ends at this many metres, and draws in this order.
fn camera_with_a_sky(name: &str, haze: u32, order: i32) -> String {
    format!(
        "#{name} bevy_camera::components::Camera3d bevy_camera::camera::Camera {{ order: {order} }} \
         {SETTINGS} {{ aerial_view_lut_max_distance: {haze}.0 }} {SKY_LIGHT}"
    )
}

/// Returns how far the haze of the view goes, when it shows a sky.
fn haze(table: &mut Table) -> Option<f32> {
    let world = table.app.world_mut();
    let mut views = world.query_filtered::<&AtmosphereSettings, With<ViewCamera>>();
    let settings = views.iter(world).next()?;
    Some(settings.aerial_view_lut_max_distance)
}

/// Returns the picture that the light of the sky goes into. Each time that the light comes, it is another one.
fn light(table: &mut Table) -> Option<AssetId<Image>> {
    let world = table.app.world_mut();
    let mut views = world.query_filtered::<&GeneratedEnvironmentMapLight, With<ViewCamera>>();
    Some(views.iter(world).next()?.environment_map.id())
}

#[test]
fn the_view_shows_the_sky_of_the_camera_that_it_begins_at() {
    let sky = "#Sky bevy_light::atmosphere::Atmosphere".to_owned();
    let things = [
        sky,
        camera_with_a_sky("First", 100, 0),
        camera_with_a_sky("Second", 200, 0),
        camera_with_a_sky("Below", 300, -1),
    ];
    let mut table = Table::with(&things[..3], &[]);
    table.rest();
    assert_eq!(haze(&mut table), Some(100.0));
    let mut table = Table::with(&things, &[]);
    table.rest();
    assert_eq!(haze(&mut table), Some(300.0));
    // The camera of a menu starts switched off, and the view switches off all of them.
    let menu =
        camera_with_a_sky("Menu", 400, -2).replace("order: -2", "order: -2, is_active: false");
    let things = [things.as_slice(), &[menu]].concat();
    let mut table = Table::with(&things, &[]);
    table.rest();
    assert_eq!(haze(&mut table), Some(300.0));
}

#[test]
fn the_eye_in_the_tree_hides_the_sky() {
    let sky = "#Sky bevy_light::atmosphere::Atmosphere".to_owned();
    let mut table = Table::with(&[sky, camera_with_a_sky("Camera", 100, 0)], &[]);
    table.rest();
    for (is_hidden, shown) in [(true, None), (false, Some(100.0))] {
        let sky = ThingNumber(table.thing("Sky").number());
        let question = HideAndLock {
            scene: table.path.clone(),
            hidden: is_hidden.then_some(sky).into_iter().collect(),
            locked: Vec::new(),
        };
        let world = table.app.world_mut();
        world.resource_mut::<HiddenOrLocked>().set(question);
        table.rounds(3);
        assert_eq!(haze(&mut table), shown);
        assert_eq!(light(&mut table).is_some(), shown.is_some());
    }
}

/// Bevy keeps the pictures of the sky from when the light came. Without a new one the light would stand still.
#[test]
fn the_light_follows_a_sky_of_another_size() {
    let sky = "#Sky bevy_light::atmosphere::Atmosphere".to_owned();
    let mut table = Table::with(&[sky, camera_with_a_sky("Camera", 100, 0)], &[]);
    table.rest();
    let before = light(&mut table);
    assert!(before.is_some());
    table.rounds(3);
    assert_eq!(light(&mut table), before);
    let set = |table: &mut Table, field: &str, value: &str| {
        let things = vec![table.thing("Camera")];
        table.edits(vec![Edit::SetValue {
            things,
            part: SETTINGS.into(),
            field: field.parse().expect("a path"),
            value: value.into(),
        }]);
        table.rounds(4);
    };
    // A new light is dark for a moment, and a person can drag this one.
    set(&mut table, "aerial_view_lut_max_distance", "150.0");
    assert_eq!(haze(&mut table), Some(150.0));
    assert_eq!(light(&mut table), before);
    set(
        &mut table,
        "sky_view_lut_size",
        "glam::UVec2 { x: 200, y: 100 }",
    );
    let after = light(&mut table);
    assert!(after.is_some() && after != before);
}

/// A camera of the scene with a light from a picture keeps that one in the game, and the sky lights nothing there.
#[test]
fn a_light_of_the_sky_is_a_square_and_leaves_another_light_alone() {
    let sky = "#Sky bevy_light::atmosphere::Atmosphere".to_owned();
    let size = "{ size: glam::UVec2 { x: 256, y: 128 } }";
    let camera = format!("{} {size}", camera_with_a_sky("Camera", 100, 0));
    let mut table = Table::with(&[sky, camera], &[]);
    table.rest();
    let picture = light(&mut table).expect("a light");
    let pictures = table.app.world().resource::<Assets<Image>>();
    let size = pictures.get(picture).expect("a picture").size();
    assert_eq!(size, UVec2::splat(256));
    let camera = table.entity(table.thing("Camera"));
    let world = table.app.world_mut();
    let mut views = world.query_filtered::<&GeneratedEnvironmentMapLight, With<ViewCamera>>();
    let own = views.single(world).expect("a light").clone();
    world.entity_mut(camera).insert(own);
    table.rounds(3);
    assert_eq!(light(&mut table), None);
    assert_eq!(haze(&mut table), Some(100.0));
}
