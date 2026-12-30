// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::asset::Assets;
use bevy::pbr::StandardMaterial;
use bevy::pbr::wireframe::WireframeConfig;
use wrensmith_link::message::{HelperKind, Refusal, Shading, ViewChange};

use super::Shown;
use crate::pace::tests::round;
use crate::questions::change_view;
use crate::tools::table::{Table, camera, thing};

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
    for kind in [HelperKind::Grid, HelperKind::Lights, HelperKind::Cameras] {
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
