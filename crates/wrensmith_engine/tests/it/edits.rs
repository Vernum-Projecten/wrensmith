// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits of the app, with the picture that a person sees.

use std::fs;

use wrensmith_link::message::{
    CameraMove, CameraStand, ChangeView, HelperKind, MoveCamera, Position, ViewChange,
};
use wrensmith_link::message::{EditScene, SceneAuthor, SceneCommand, SceneEdit, ThingNumber};
use wrensmith_link::message::{ListThings, SceneText, ThingHolder, ThingPlace};

use crate::app_side::{Outcome, is_green, is_red};
use crate::desk::{App, LONG, SCENE, is_blue, is_not_blue};
use crate::project::{Project, TRANSFORM, flat_scene, place, scene, sprite, write_cube};

const RED: [f32; 3] = [0.9, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 0.9, 0.0];
const SPRITE: &str = "bevy_sprite::sprite::Sprite";

/// The middle of the view of the desk.
const MIDDLE: (u32, u32) = (320, 200);

impl App {
    /// Edits the scene as a person does, and returns the things that the edit is about.
    pub(crate) fn edit(&self, edit: SceneEdit) -> Outcome<Vec<ThingNumber>> {
        self.edit_during(edit, None)
    }

    pub(crate) fn edit_during(
        &self,
        edit: SceneEdit,
        gesture: Option<u64>,
    ) -> Outcome<Vec<ThingNumber>> {
        let command = SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture,
        };
        let scene = scene(SCENE);
        Ok(self.opened.ask(EditScene { scene, command }).wait()?.things)
    }

    /// Finds a thing at the top of the scene by its name.
    pub(crate) fn thing(&self, name: &str) -> Outcome<ThingNumber> {
        let question = ListThings {
            scene: scene(SCENE),
            of: ThingHolder::Top,
            from: 0,
            most: 1000,
        };
        let mut things = self.opened.ask(question).wait()?.things.into_iter();
        let is_it = |found: Option<&str>| found == Some(name);
        let thing = things.find(|thing| is_it(thing.name.as_ref().map(SceneText::as_str)));
        Ok(thing.ok_or("a thing with this name")?.thing)
    }
}

fn paint(thing: ThingNumber, colour: [f32; 3]) -> SceneEdit {
    SceneEdit::ReplacePart {
        things: vec![thing],
        part: SPRITE.into(),
        new: sprite(colour, 100.0, 100.0).into(),
    }
}

#[test]
fn the_view_shows_each_edit_and_each_undo() -> Outcome {
    let app = App::with(&flat_scene(RED))?;
    let drawing = app.draws()?;
    drawing.wait_for(MIDDLE, "the scene", is_red)?;
    let square = app.thing("Square")?;
    app.edit(paint(square, GREEN))?;
    drawing.wait_for(MIDDLE, "the edit", is_green)?;
    app.undo()?;
    drawing.wait_for(MIDDLE, "the undo", is_red)?;
    app.edit(paint(square, GREEN))?;
    let text = app.save()?;
    assert!(text.contains("green: 0.9"), "{text}");
    Ok(())
}

/// A cube comes in front of another one, and then goes to the side.
#[test]
fn what_an_edit_adds_and_moves_is_in_the_view() -> Outcome {
    let project = Project::new()?;
    let models = project.path("assets/models");
    // The sun makes a bright green almost white.
    write_cube(&project.path("assets"), [0.0, 0.2, 0.0])?;
    fs::rename(models.join("cube.gltf"), models.join("green.gltf"))?;
    write_cube(&project.path("assets"), RED)?;
    let cube = |name: &str, model: &str, place: String| {
        format!(
            "#{name} {place} \
             bevy_world_serialization::components::WorldAssetRoot(\"models/{model}.gltf#Scene0\")"
        )
    };
    let camera = "#Camera bevy_camera::components::Camera3d";
    let sun = "#Sun bevy_light::directional_light::DirectionalLight";
    let first = format!(
        "{camera} {} -- {sun} -- {}",
        place(0.0, 0.0, 6.0),
        cube("Red", "cube", TRANSFORM.to_owned())
    );
    project.write(SCENE, first)?;
    let app = App::open(project)?;
    let drawing = app.draws()?;
    drawing.wait_for(MIDDLE, "the red cube", is_red)?;
    let added = app.edit(SceneEdit::Add {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: cube("Green", "green", place(0.0, 0.0, 2.0)).into(),
    })?;
    drawing.wait_for(MIDDLE, "the green cube", is_green)?;
    app.edit(SceneEdit::SetValue {
        things: added,
        part: TRANSFORM.into(),
        field: "translation.x".into(),
        value: "500.0".into(),
    })?;
    drawing.wait_for(MIDDLE, "the red cube again", is_red)?;
    let text = app.save()?;
    assert!(
        text.contains("#Green") && text.contains("x: 500.0"),
        "{text}"
    );
    Ok(())
}

/// A model of a cube comes with an edit, as from the list of files.
#[test]
fn a_model_that_an_edit_brings_is_loaded() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), RED)?;
    let camera = format!(
        "#Camera bevy_camera::components::Camera3d {} -- #Light bevy_light::ambient_light::AmbientLight",
        place(0.0, 0.0, 3.0)
    );
    project.write(SCENE, camera)?;
    let app = App::open(project)?;
    let drawing = app.draws()?;
    app.wait_for_view()?;
    let sun = "#Sun bevy_light::directional_light::DirectionalLight";
    let model = "bevy_world_serialization::components::WorldAssetRoot(\"models/cube.gltf#Scene0\")";
    let things = format!("{sun} -- #Cube {TRANSFORM} {model}");
    let place = ThingPlace::LastIn(ThingHolder::Top);
    app.edit(SceneEdit::Add {
        place,
        things: things.into(),
    })?;
    drawing.wait_for(MIDDLE, "the cube", is_red)
}

/// The sky of the scene shows in the view, goes and comes back with it, and follows its sun.
#[test]
fn the_view_shows_the_sky_of_the_scene() -> Outcome {
    let sky = "#Sky bevy_light::atmosphere::Atmosphere";
    let sun = format!(
        "#Sun bevy_light::directional_light::DirectionalLight {TRANSFORM} {{ rotation: glam::Quat {{ x: -0.5, w: 0.8660254 }} }}"
    );
    // The graphics card refuses a light whose sides differ.
    let camera = "#Camera bevy_camera::components::Camera3d \
        bevy_pbr::atmosphere::AtmosphereSettings bevy_light::probe::AtmosphereEnvironmentMapLight \
        { size: glam::UVec2 { x: 256, y: 128 } }";
    let app = App::with(&format!("{sky} -- {sun} -- {camera}"))?;
    let drawing = app.draws()?;
    // A scene that comes into the view places the camera, so it has to be there before this moves it.
    app.wait_for_view()?;
    // Above the horizon, and away from the grid.
    let at = (320, 60);
    let place = |y, z| Position::new(0.0, y, z).ok_or("a place");
    let to = CameraMove::Stand(CameraStand {
        at: place(1.5, 8.0)?,
        target: place(2.0, 0.0)?,
    });
    drawing
        .engine
        .ask(MoveCamera { to, number: 0 }, LONG)
        .wait()?;
    drawing.wait_for(at, "the sky", is_blue)?;
    let shows = |shown| -> Outcome {
        let kind = HelperKind::Sky;
        let changes = vec![ViewChange::Helper { kind, shown }];
        drawing
            .engine
            .ask(ChangeView { changes, number: 0 }, LONG)
            .wait()?;
        Ok(())
    };
    shows(false)?;
    drawing.wait_for(at, "the view without the sky", is_not_blue)?;
    shows(true)?;
    drawing.wait_for(at, "the sky again", is_blue)?;
    let things = vec![app.thing("Sky")?];
    app.edit(SceneEdit::Remove { things })?;
    drawing.wait_for(at, "the scene without its sky", is_not_blue)?;
    app.undo()?;
    drawing.wait_for(at, "the sky after the undo", is_blue)?;
    // The sun goes below the ground, and the night comes.
    app.edit(SceneEdit::SetValue {
        things: vec![app.thing("Sun")?],
        part: TRANSFORM.into(),
        field: "rotation".into(),
        value: "glam::Quat { x: 0.70710677, w: 0.70710677 }".into(),
    })?;
    // The day is blue, and so is the grey of a view without a sky. What is left at night is darker and brown.
    drawing.wait_for(at, "the night", |[red, _, blue]| blue < red && red < 60)
}
