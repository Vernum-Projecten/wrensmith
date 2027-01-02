// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parts of Bevy that the loader adds, in the whole engine. `tools/bevy-values` has the same ones in a game.

use std::collections::BTreeSet;

use wrensmith_link::message::{PartFrom, ThingValues, TypeInfo};

use super::*;
use crate::pace::tests::{engine, round};
use crate::scene::shown::values_of;

/// Each part, and a value of it with another one than at the start.
const PARTS: &[(&str, Option<(&str, &str)>)] = &[
    ("bevy_camera::visibility::NoAutoAabb", None),
    (
        "bevy_camera_controller::free_camera::FreeCamera",
        Some(("walk_speed", "7.5")),
    ),
    (
        "bevy_camera_controller::pan_camera::PanCamera",
        Some(("mouse_pan_settings.enabled", "false")),
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::controller::component::PanOrbitCamera",
        Some(("last_anchor_depth", "-7.5")),
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicator",
        Some(("enabled", "false")),
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::extensions::independent_skybox::IndependentSkybox",
        Some(("brightness", "7.5")),
    ),
    // Bevy ends the whole program for this one on a camera with smooth edges, as this one is.
    (
        "bevy_core_pipeline::oit::OrderIndependentTransparencySettings",
        Some(("alpha_threshold", "0.25")),
    ),
    (
        "bevy_pbr::atmosphere::AtmosphereSettings",
        Some(("sky_max_samples", "7")),
    ),
    (
        "bevy_light::atmosphere::Atmosphere",
        Some(("inner_radius", "7.5")),
    ),
    (
        "bevy_light::directional_light::SunDisk",
        Some(("intensity", "7.5")),
    ),
    (
        "bevy_light::probe::AtmosphereEnvironmentMapLight",
        Some(("intensity", "7.5")),
    ),
    ("bevy_pbr::decal::forward::ForwardDecal", None),
    (
        "bevy_post_process::effect_stack::lens_distortion::LensDistortion",
        Some(("intensity", "0.25")),
    ),
    (
        "bevy_text::cursor::TextCursorStyle",
        Some(("selection_radius", "0.25")),
    ),
    ("bevy_text::text::Strikethrough", None),
    ("bevy_text::text::Underline", None),
];

fn values(app: &mut App, thing: ThingId) -> ThingValues {
    app.world_mut().resource_scope(|world, held: Mut<Held>| {
        values_of(world, held.scene.document(), thing).expect("a thing")
    })
}

#[test]
fn each_part_is_added_and_changed_and_is_there_when_the_scene_is_opened_again() {
    let mut app = engine();
    for (part, changed) in PARTS {
        open(&mut app, "#Camera bevy_camera::components::Camera3d");
        let camera = named(&app, "Camera");
        let things = vec![camera];
        let added = (*part).to_owned();
        assert!(
            run(
                &mut app,
                Edit::AddPart {
                    things,
                    part: added
                }
            ),
            "{part}"
        );
        if let Some((field, value)) = changed {
            let edit = Edit::SetValue {
                things: vec![camera],
                part: (*part).to_owned(),
                field: field.parse().expect("a way"),
                value: (*value).to_owned(),
            };
            assert!(run(&mut app, edit), "{part}");
        }
        for _ in 0..3 {
            round(&mut app);
        }
        let text = scene(&app).document().write();
        for is_again in [false, true] {
            if is_again {
                open(&mut app, &text);
            }
            let camera = named(&app, "Camera");
            let now = values(&mut app, camera);
            assert!(
                now.misfits.is_empty() && now.left_out.is_empty(),
                "{part}: {now:?}"
            );
            let found = now.parts.iter().find(|it| it.name.as_str() == *part);
            let found = found.expect(part);
            assert_eq!(found.from, PartFrom::File);
            let value = serde_json::to_string(&found.value).expect("a text");
            let (_, expected) = changed.unwrap_or_default();
            assert!(value.contains(expected), "{part}: {value}");
        }
        take(app.world_mut());
    }
}

/// Bevy ends the program for one of these on a camera, and the others move it. So a scene inside another one
/// has them in the game only, as the open scene itself.
#[test]
fn what_stays_out_of_the_view_also_stays_out_of_a_scene_in_it() -> crate::desk::Outcome {
    let top = "#Top :\"inner.bsn\"";
    let inner = "#Inner CHILDREN [
        #Camera bevy_camera::components::Camera3d
        bevy_camera_controller::free_camera::FreeCamera
        bevy_core_pipeline::oit::OrderIndependentTransparencySettings
        bevy_light::probe::AtmosphereEnvironmentMapLight
    ]";
    let mut both = super::bases::Both::with(&[("top.bsn", top), ("inner.bsn", inner)], |app| {
        wrensmith_loader::parts::add_to(app);
    })?;
    let world = both.view.world_mut();
    let mut things = world.query::<(Entity, &bevy::ecs::name::Name)>();
    let camera = things
        .iter(world)
        .find(|(_, name)| name.as_str() == "Camera");
    let (camera, _) = camera.ok_or("a camera")?;
    let has = world.inspect_entity(camera)?;
    let has: Vec<String> = has.map(|it| it.1.name().to_string()).collect();
    let out = ["FreeCamera", "OrderIndependent", "AtmosphereEnvironment"];
    let is_out = |name: &String| out.iter().any(|it| name.contains(it));
    assert!(!has.iter().any(is_out), "{has:?}");
    Ok(())
}

/// The engine that stands in for this one in the tests of the app goes by the same list.
#[test]
fn the_parts_that_the_view_is_built_without_are_in_the_list() {
    let app = engine();
    let list = include_str!("../../../../../../data/bevy/parts.toml");
    let all: Vec<&str> = list
        .lines()
        .filter_map(|line| line.strip_prefix("[part.\"")?.strip_suffix("\"]"))
        .collect();
    let types = all.iter().map(|part| (*part).into()).collect();
    let question = wrensmith_link::message::DescribeTypes { types };
    let known = crate::values::describe(app.world(), &question).types;
    let known: BTreeSet<&str> = known.iter().map(|it| it.name.as_str()).collect();
    let unknown: BTreeSet<&str> = all.into_iter().filter(|it| !known.contains(it)).collect();
    let listed = include_str!("../../../../../../data/bevy/not-in-view.txt");
    let listed: BTreeSet<&str> = listed
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let text: Vec<&str> = unknown.iter().copied().collect();
    assert_eq!(unknown, listed, "\n{}\n", text.join("\n"));
}

/// A planet without a place is below the scene, as in Bevy, and stays there when something else changes.
#[test]
fn the_sky_stays_around_the_scene() {
    let mut app = engine();
    let sky = "bevy_light::atmosphere::Atmosphere";
    open(&mut app, &format!("#Sky {sky} {{ inner_radius: 50.0 }}"));
    let thing = named(&app, "Sky");
    let height = |app: &App| {
        let shown = app.world().resource::<ShownScene>();
        let place = shown.entity_of(thing).and_then(|it| app.world().get(it));
        place.map(|place: &bevy::transform::components::GlobalTransform| place.translation().y)
    };
    round(&mut app);
    assert_eq!(height(&app), Some(-50.0));
    let larger = Edit::SetValue {
        things: vec![thing],
        part: sky.to_owned(),
        field: "inner_radius".parse().expect("a way"),
        value: "60.0".to_owned(),
    };
    assert!(run(&mut app, larger));
    round(&mut app);
    assert_eq!(height(&app), Some(-60.0));
}

/// The window "Add component" asks for a start value, and for a value first when there is none.
#[test]
fn each_part_says_what_it_starts_with() {
    let app = engine();
    let types = PARTS.iter().map(|(part, _)| (*part).into()).collect();
    let question = wrensmith_link::message::DescribeTypes { types };
    let known = crate::values::describe(app.world(), &question).types;
    for (part, _) in PARTS {
        let is_it = |it: &&TypeInfo| it.name.as_str() == *part;
        let kind = known.iter().find(is_it).expect(part);
        assert!(kind.start.is_some(), "{part}");
    }
}
