// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::asset::Assets;
use bevy::color::color_difference::EuclideanDistance as _;
use bevy::color::{Color, ColorToComponents as _, LinearRgba, Oklaba};
use bevy::math::{Mat3, Vec3};
use bevy::pbr::StandardMaterial;
use bevy::pbr::wireframe::WireframeConfig;
use wrensmith_link::message::{HelperKind, Refusal, Shading, ViewChange};

use super::{AXES, Shown};
use crate::pace::tests::round;
use crate::questions::change_view;
use crate::tools::table::{Table, camera, thing};
use crate::tools::{darker, lighter};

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
