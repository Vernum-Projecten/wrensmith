// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The background and the light that a scene sets, in the picture that a person sees.

use wrensmith_link::message::{HelperKind, SceneEdit, ViewChange};

use crate::ENGINE;
use crate::app_side::{Outcome, is_green, is_red, middle, pixel, start, view};
use crate::desk::{App, SCENE};
use crate::project::{Project, deep_scene, write_cube};

const SETTINGS: &str = "wrensmith_loader::SceneSettings";
const BACKGROUND: &str = "bevy_camera::clear_color::ClearColor";

/// Nothing of a scene is in this corner of the view.
const CORNER: (u32, u32) = (4, 396);

#[test]
fn the_view_shows_the_background_and_the_light_of_its_scene() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [1.0, 1.0, 1.0])?;
    // No other light falls on the cube.
    let plain = deep_scene(1)?.replace("shadow_maps_enabled: true", "illuminance: 0.0");
    let settings = "#Settings wrensmith_loader::SceneSettings
        bevy_camera::clear_color::ClearColor(bevy_color::color::Color::Srgba(
            bevy_color::srgba::Srgba { red: 0.9, green: 0.0, blue: 0.0 }))
        bevy_light::ambient_light::GlobalAmbientLight {
            color: bevy_color::color::Color::Srgba(
                bevy_color::srgba::Srgba { red: 0.0, green: 1.0, blue: 0.0 }),
            brightness: 2000.0,
        }
        --
        ";
    project.write("assets/plain.bsn", &plain)?;
    project.write("assets/set.bsn", format!("{settings}{plain}"))?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    running.change(vec![ViewChange::Helper {
        kind: HelperKind::Grid,
        shown: false,
    }])?;
    let size = running.engine.input(view(256, 256, 1.0));
    running.load("assets/set.bsn")?;
    running.wait_for_picture(size, |picture| {
        is_green(middle(picture)) && is_red(pixel(picture, 2, 2))
    })?;
    running.load("assets/plain.bsn")?;
    running.wait_for_picture(size, |picture| {
        !is_green(middle(picture)) && !is_red(pixel(picture, 2, 2))
    })?;
    Ok(())
}

#[test]
fn an_edit_of_the_background_shows_and_goes_back() -> Outcome {
    let colour = |red: f32, green: f32| {
        format!(
            "{BACKGROUND}(bevy_color::color::Color::Srgba(
                bevy_color::srgba::Srgba {{ red: {red:?}, green: {green:?}, blue: 0.0 }}))"
        )
    };
    let project = Project::new()?;
    let red = colour(0.9, 0.0);
    project.write(
        SCENE,
        format!("#Camera bevy_camera::components::Camera3d -- #Settings {SETTINGS} {red}"),
    )?;
    let app = App::open(project)?;
    let drawing = app.draws()?;
    drawing.wait_for(CORNER, "the red background", is_red)?;
    let settings = app.thing("Settings")?;
    app.edit(SceneEdit::ReplacePart {
        things: vec![settings],
        part: BACKGROUND.into(),
        new: colour(0.0, 0.9).into(),
    })?;
    drawing.wait_for(CORNER, "the green background", is_green)?;
    app.undo()?;
    drawing.wait_for(CORNER, "the red background again", is_red)?;
    app.edit(SceneEdit::RemovePart {
        things: vec![settings],
        part: BACKGROUND.into(),
    })?;
    drawing.wait_for(CORNER, "no background of the scene", |colour| {
        !is_red(colour)
    })?;
    Ok(())
}
