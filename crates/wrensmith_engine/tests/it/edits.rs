// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits, saves and a crash, with the picture that a person sees.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    EditScene, KeepWork, ListThings, LookAtScene, Question, SaveScene, SceneAuthor, SceneCommand,
    SceneEdit, SceneState, SceneText, ThingHolder, ThingNumber, ThingPlace, Undo, WorkFolder,
};
use wrensmith_scene::file::Recovery;

use crate::ENGINE;
use crate::app_side::{LONG, Outcome, Running, is_green, is_red, middle, start, view};
use crate::project::{Project, TRANSFORM, flat_scene, place, scene, sprite, write_cube};

const RED: [f32; 3] = [0.9, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 0.9, 0.0];
const SCENE: &str = "assets/a.bsn";
const SPRITE: &str = "bevy_sprite::sprite::Sprite";

impl Running {
    pub(crate) fn ask<Q: Question>(&self, question: Q) -> Result<Q::Answer, AskError> {
        self.engine.ask(question, LONG).wait()
    }

    pub(crate) fn edit(&self, path: &str, edit: SceneEdit) -> Result<Vec<ThingNumber>, AskError> {
        let command = SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture: None,
        };
        let scene = scene(path);
        Ok(self.ask(EditScene { scene, command })?.things)
    }

    /// Finds a thing by its name.
    fn thing(&self, of: ThingHolder, name: &str) -> Outcome<ThingNumber> {
        let things = self.ask(ListThings {
            scene: scene(SCENE),
            of,
            from: 0,
            most: 1000,
        })?;
        let mut things = things.things.into_iter();
        let is_it = |found: Option<&str>| found == Some(name);
        let thing = things.find(|thing| is_it(thing.name.as_ref().map(SceneText::as_str)));
        Ok(thing.ok_or("a thing with this name")?.thing)
    }

    /// Returns the square, which stands in the list at the top of the scene.
    fn square(&self) -> Outcome<ThingNumber> {
        let list = self.ask(ListThings {
            scene: scene(SCENE),
            of: ThingHolder::Top,
            from: 0,
            most: 1,
        })?;
        let of = ThingHolder::Thing {
            thing: list.things[0].thing,
            relationship: "bevy_ecs::hierarchy::Children".into(),
        };
        self.thing(of, "Square")
    }

    fn state(&self) -> Result<SceneState, AskError> {
        let scene = scene(SCENE);
        self.ask(LookAtScene { scene })
    }
}

fn paint(thing: ThingNumber, colour: [f32; 3]) -> SceneEdit {
    SceneEdit::ReplacePart {
        things: vec![thing],
        part: SPRITE.into(),
        new: sprite(colour, 100.0, 100.0).into(),
    }
}

fn wait_until(what: &str, is_so: impl Fn() -> Outcome<bool>) -> Outcome {
    let start = Instant::now();
    while !is_so()? {
        if start.elapsed() > LONG {
            return Err(format!("{what} never comes").into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

#[test]
fn the_view_shows_each_edit_and_what_changed_outside() -> Outcome {
    let project = Project::new()?;
    project.write(SCENE, flat_scene(RED))?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(200, 200, 1.0));
    running.open(&project)?;
    running.load(SCENE)?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    let square = running.square()?;

    running.edit(SCENE, paint(square, GREEN))?;
    running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    running.ask(Undo {
        scene: scene(SCENE),
    })?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    running.edit(SCENE, paint(square, GREEN))?;
    let state = running.ask(SaveScene {
        scene: scene(SCENE),
    })?;
    assert!(!state.is_unsaved);
    let text = fs::read_to_string(project.path(SCENE))?;
    assert!(text.contains("green: 0.9"), "{text}");

    project.write(SCENE, flat_scene(RED))?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    assert!(!running.state()?.is_unsaved);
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
    let running = start(ENGINE)?;
    let size = running.engine.input(view(200, 200, 1.0));
    running.open(&project)?;
    running.load(SCENE)?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    let added = running.edit(
        SCENE,
        SceneEdit::Add {
            place: ThingPlace::LastIn(ThingHolder::Top),
            things: cube("Green", "green", place(0.0, 0.0, 2.0)).into(),
        },
    )?;
    running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    running.edit(
        SCENE,
        SceneEdit::SetValue {
            things: added,
            part: TRANSFORM.into(),
            field: "translation.x".into(),
            value: "500.0".into(),
        },
    )?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    running.ask(SaveScene {
        scene: scene(SCENE),
    })?;
    let text = fs::read_to_string(project.path(SCENE))?;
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
    let running = start(ENGINE)?;
    let size = running.engine.input(view(200, 200, 1.0));
    running.open(&project)?;
    running.load(SCENE)?;
    let sun = "#Sun bevy_light::directional_light::DirectionalLight";
    let model = "bevy_world_serialization::components::WorldAssetRoot(\"models/cube.gltf#Scene0\")";
    let things = format!("{sun} -- #Cube {TRANSFORM} {model}");
    let place = ThingPlace::LastIn(ThingHolder::Top);
    running.edit(
        SCENE,
        SceneEdit::Add {
            place,
            things: things.into(),
        },
    )?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    Ok(())
}

#[test]
fn unsaved_edits_are_in_the_view_after_a_crash() -> Outcome {
    let (project, kept) = (Project::new()?, tempfile::tempdir()?);
    project.write(SCENE, flat_scene(RED))?;
    let start = || -> Outcome<Running> {
        let running = start(ENGINE)?;
        let folder = WorkFolder::new(kept.path().join("recovery"))?;
        running.ask(KeepWork { folder })?;
        running.open(&project)?;
        running.load(SCENE)?;
        Ok(running)
    };
    let mut running = start()?;
    let square = running.square()?;
    running.edit(SCENE, paint(square, GREEN))?;
    let count =
        || -> Outcome<usize> { Ok(Recovery::left_behind(&kept.path().join("recovery"))?.len()) };
    wait_until("the file for a crash", || Ok(count()? == 1))?;
    running.process.kill()?;
    drop(running);

    let running = start()?;
    let size = running.engine.input(view(200, 200, 1.0));
    running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    let state = running.state()?;
    assert!(state.came_back && state.is_unsaved, "{state:?}");
    assert_eq!(fs::read_to_string(project.path(SCENE))?, flat_scene(RED));
    running.ask(SaveScene {
        scene: scene(SCENE),
    })?;
    assert!(fs::read_to_string(project.path(SCENE))?.contains("green: 0.9"));
    wait_until("the end of that file", || Ok(count()? == 0))
}
