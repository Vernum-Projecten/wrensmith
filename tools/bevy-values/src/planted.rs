// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small games with a mistake. `prove` has to find each of them before it tries our list.

use bevy::prelude::*;

use super::{Expected, FOR_RAYS, Tried, component};

/// A part that every planted game has.
#[derive(Component)]
struct Planted;

const fn planted(ty: &'static str, code: fn(&mut App)) -> Tried {
    Tried {
        ty,
        used: "add",
        on: Some("empty"),
        ready_on: None,
        untried: None,
        camera: &[],
        without: None,
        beside: &[],
        read_by: None,
        without_code: None,
        expected: Expected {
            alone: None,
            says: None,
        },
        needed: None,
        value: Some(|_| component(Planted)),
        ready_value: None,
        has_code: true,
        code,
    }
}

/// Games with a mistake, and what `prove` has to say about each. Otherwise its answers mean nothing.
pub static PLANTED: &[(Tried, &str)] = &[
    (
        planted("planted::ends::Planted", |app| {
            app.add_systems(
                Update,
                |mut ends: MessageWriter<AppExit>, _: Single<&Planted>| {
                    ends.write(AppExit::error());
                },
            );
        }),
        "it ends the game",
    ),
    (
        planted("planted::leaves_early::Planted", |app| {
            app.add_systems(Update, |_: Single<&Planted>| std::process::exit(0));
        }),
        "before its last picture",
    ),
    (
        planted("planted::taken_away::Planted", |app| {
            app.add_systems(
                Update,
                |mut commands: Commands, it: Single<Entity, With<Planted>>| {
                    commands.entity(*it).remove::<Planted>();
                },
            );
        }),
        "not there any more",
    ),
    (
        planted("planted::warns::Planted", |app| {
            app.add_systems(Update, |_: Single<&Planted>| warn!("a planted warning"));
        }),
        "a planted warning",
    ),
    (
        planted("planted::panics::Planted", |app| {
            app.add_systems(Update, |_: Single<&Planted>| panic!("planted"));
        }),
        "panicked at",
    ),
    (
        planted("planted::nobody_knows_it::Planted", |_| {}),
        "nothing in Bevy knows it",
    ),
    (
        planted("planted::on_the_wrong_thing::Planted", |app| {
            app.add_systems(Update, |_: Query<&Planted, With<Camera>>| {});
        }),
        "no system reads it on this thing",
    ),
    (
        Tried {
            on: Some("shape"),
            value: Some(|_| component(bevy::ui_render::UiAntiAlias::Off)),
            beside: &[&["Camera3d"]],
            read_by: Some("extract_ui_camera_view"),
            ..planted("planted::for_a_camera_on_a_shape::UiAntiAlias", |_| {})
        },
        "no system reads it on this thing",
    ),
    (
        Tried {
            on: Some("camera"),
            value: Some(|_| component(EnvironmentMapLight::default())),
            ..planted(
                "planted::a_sky_without_pictures::EnvironmentMapLight",
                |_| {},
            )
        },
        "expects dimension = Cube",
    ),
    (
        Tried {
            on: Some("camera among shapes for rays"),
            value: Some(|_| component(bevy::solari::pathtracer::Pathtracer::default())),
            needed: Some(FOR_RAYS),
            ..planted("planted::rays_on_a_usual_camera::Pathtracer", |app| {
                app.add_plugins(bevy::solari::SolariPlugins);
                app.add_plugins(bevy::solari::pathtracer::PathtracingPlugin);
            })
        },
        "do not contain required usage flags TextureUsages(STORAGE_BINDING)",
    ),
];
