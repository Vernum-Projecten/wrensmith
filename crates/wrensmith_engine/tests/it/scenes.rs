// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Projects and scenes over the real connection.

use std::fs;
use std::thread;
use std::time::Duration;

use wrensmith_link::app::{AskError, News};
use wrensmith_link::message::{
    CloseProject, CloseScene, Event, HelperKind, LoadScene, OpenProject, Reason, ReasonCode,
    Refusal, UnsavedEdits, ViewChange,
};

use crate::ENGINE;
use crate::app_side::{
    LONG, Outcome, Process, Running, is_green, is_red, let_in, middle, start, view, wait_until,
};
use crate::project::{Project, TRANSFORM, deep_scene, flat_scene, scene, write_cube};

/// Whether a pixel has the colour of a project.
type Fits = fn([u8; 3]) -> bool;

fn refusal<T: std::fmt::Debug>(answer: Result<T, AskError>) -> Refusal {
    match answer {
        Err(AskError::Refused(refusal)) => refusal,
        other => panic!("{other:?}"),
    }
}

fn close(running: &Running, path: &str) -> Result<(), AskError> {
    close_with(running, path, UnsavedEdits::Keep)
}

fn close_with(running: &Running, path: &str, unsaved: UnsavedEdits) -> Result<(), AskError> {
    let question = CloseScene {
        scene: scene(path),
        unsaved,
    };
    running.engine.ask(question, LONG).wait().map(|_| ())
}

#[test]
fn a_scene_needs_a_project() -> Outcome {
    let running = start(ENGINE)?;
    assert_eq!(
        refusal(running.try_load("assets/a.bsn")),
        Refusal::NoProject
    );
    assert_eq!(
        refusal(close(&running, "assets/a.bsn")),
        Refusal::SceneNotOpen
    );
    let closed = running.engine.ask(CloseProject::default(), LONG).wait();
    running.explain("close the project", closed)?;
    let gone = Project::new()?;
    let folder = gone.trusted()?;
    drop(gone);
    let opened = running
        .engine
        .ask(
            OpenProject {
                folder,
                unsaved: UnsavedEdits::Keep,
            },
            LONG,
        )
        .wait();
    assert!(matches!(
        refusal(opened),
        Refusal::ProjectNotReadable { .. }
    ));
    assert_eq!(
        refusal(running.try_load("assets/a.bsn")),
        Refusal::NoProject
    );
    Ok(())
}

#[test]
fn an_empty_scene_says_so_each_time() -> Outcome {
    let project = Project::new()?;
    project.write("assets/empty.bsn", "// Nothing yet.\n")?;
    project.write("assets/red.bsn", flat_scene([0.9, 0.0, 0.0]))?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    for _ in 0..2 {
        assert!(running.load("assets/empty.bsn")?.is_empty);
        assert!(!running.load("assets/red.bsn")?.is_empty);
    }
    Ok(())
}

#[test]
fn the_view_shows_the_scene_that_was_opened_last() -> Outcome {
    let project = Project::new()?;
    project.write("assets/red.bsn", flat_scene([0.9, 0.0, 0.0]))?;
    project.write("assets/green.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    project.write("assets/broken.bsn", "#A\nbevy::Thing {")?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/red.bsn")?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    running.load("assets/green.bsn")?;
    running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    let refused = refusal(running.try_load("assets/broken.bsn"));
    assert!(
        matches!(refused, Refusal::SceneNotReadable { line: Some(2), .. }),
        "{refused:?}"
    );
    assert_eq!(
        refusal(running.try_load("assets/none.bsn")),
        Refusal::SceneNotFound
    );
    let same = running.engine.input(view(65, 65, 1.0));
    let picture = running.wait_for_picture(same, |_| true)?;
    assert!(
        is_green(middle(&picture)),
        "the good scene stays after a bad one"
    );
    // It is open, so its file is not needed any more. Then the view has the only copy.
    let red = project.path("assets/red.bsn");
    let only = Refusal::HasUnsavedEdits {
        scenes: vec![scene("assets/red.bsn")],
    };
    wait_until("the engine to see that the file is gone", || {
        fs::remove_file(&red)?;
        running.load("assets/red.bsn")?;
        running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
        // It looks at the files twice a second.
        thread::sleep(Duration::from_secs(1));
        match close(&running, "assets/red.bsn") {
            Ok(()) => {
                project.write("assets/red.bsn", flat_scene([0.9, 0.0, 0.0]))?;
                running.load("assets/red.bsn")?;
                Ok(false)
            }
            refused => {
                assert_eq!(refusal(refused), only);
                Ok(true)
            }
        }
    })?;
    close_with(&running, "assets/red.bsn", UnsavedEdits::ThrowAway)?;
    running.wait_for_picture(size, |picture| !is_red(middle(picture)))?;
    close(&running, "assets/green.bsn")?;
    assert_eq!(
        refusal(close(&running, "assets/green.bsn")),
        Refusal::SceneNotOpen
    );
    Ok(())
}

#[test]
fn the_view_shows_what_another_program_did_to_the_file() -> Outcome {
    const SCENE: &str = "assets/a.bsn";
    let project = Project::new()?;
    project.write(SCENE, flat_scene([0.9, 0.0, 0.0]))?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(200, 200, 1.0));
    running.open(&project)?;
    running.load(SCENE)?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    project.write(SCENE, flat_scene([0.0, 0.9, 0.0]))?;
    running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    // A program can also stop in the middle of its work, and go on later.
    project.write(SCENE, "#A\nbevy::Thing {")?;
    thread::sleep(Duration::from_millis(1500));
    let same = running.engine.input(view(201, 201, 1.0));
    running.wait_for_picture(same, |picture| is_green(middle(picture)))?;
    fs::remove_file(project.path(SCENE))?;
    project.write(SCENE, flat_scene([0.9, 0.0, 0.0]))?;
    running.wait_for_picture(same, |picture| is_red(middle(picture)))?;
    close(&running, SCENE)?;
    Ok(())
}

#[test]
fn a_file_with_the_same_name_in_the_next_project_is_the_right_one() -> Outcome {
    let (first, second) = (Project::new()?, Project::new()?);
    let running = start(ENGINE)?;
    let size = running.engine.input(view(64, 64, 1.0));
    for (project, colour) in [(&first, [0.8, 0.05, 0.05]), (&second, [0.05, 0.6, 0.05])] {
        write_cube(&project.path("assets"), colour)?;
        project.write("assets/deep.bsn", deep_scene(1)?)?;
    }
    // One of its lines is red too.
    running.change(vec![ViewChange::Helper {
        kind: HelperKind::Grid,
        shown: false,
    }])?;
    running.open(&first)?;
    running.load("assets/deep.bsn")?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    let turns: [(&Project, Fits); 2] = [(&second, is_green), (&first, is_red)];
    for _ in 0..3 {
        for (project, fits) in turns {
            // Nobody waits between these two.
            let folder = project.trusted()?;
            let opened = running.engine.ask(
                OpenProject {
                    folder,
                    unsaved: UnsavedEdits::Keep,
                },
                LONG,
            );
            let question = LoadScene {
                scene: scene("assets/deep.bsn"),
            };
            let loaded = running.engine.ask(question, LONG);
            opened.wait()?;
            loaded.wait()?;
            running.wait_for_picture(size, |picture| fits(middle(picture)))?;
        }
    }
    Ok(())
}

#[test]
fn a_model_that_is_still_read_stays_out_of_the_next_project() -> Outcome {
    /// Reading this takes longer than closing a project.
    const LARGE: u64 = 64 << 20;
    let (first, second) = (Project::new()?, Project::new()?);
    let running = start(ENGINE)?;
    let size = running.engine.input(view(64, 64, 1.0));
    // One of its lines is red too.
    running.change(vec![ViewChange::Helper {
        kind: HelperKind::Grid,
        shown: false,
    }])?;
    for (project, colour) in [(&first, [0.8, 0.05, 0.05]), (&second, [0.05, 0.6, 0.05])] {
        write_cube(&project.path("assets"), colour)?;
        project.write("assets/deep.bsn", deep_scene(1)?)?;
    }
    // The model of the first one names a large file too, which is all zeros.
    fs::File::create(first.path("assets/models/large.bin"))?.set_len(LARGE)?;
    let model = first.path("assets/models/cube.gltf");
    let text = fs::read_to_string(&model)?;
    let (before, _) = text.rsplit_once(']').ok_or("a list of files")?;
    let text = format!("{before}, {{ \"uri\": \"large.bin\", \"byteLength\": {LARGE} }}] }}");
    fs::write(&model, text)?;
    for _ in 0..3 {
        running.open(&first)?;
        running.load("assets/deep.bsn")?;
        // Nobody waits for its model.
        running.open(&second)?;
        running.load("assets/deep.bsn")?;
        running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    }
    Ok(())
}

#[test]
fn what_is_wrong_with_the_files_of_a_scene_is_told() -> Outcome {
    let project = Project::new()?;
    let model =
        |path: &str| format!("bevy_world_serialization::components::WorldAssetRoot(\"{path}\")");
    let things = [
        model("models/none.gltf#Scene0"),
        model("models/bad.gltf#Scene0"),
        model("models/cube.gltf#Scene7"),
        model("../secret.gltf#Scene0"),
        "village::Goblin { hunger: 3 }".to_owned(),
    ];
    let text = things.join("\n--\n");
    project.write("assets/a.bsn", text)?;
    project.write("assets/models/bad.gltf", "no model")?;
    write_cube(&project.path("assets"), [1.0, 0.0, 0.0])?;
    // Whoever looks for a fault may have turned on the lines of Bevy, which hold such content.
    let process = Process::start(ENGINE, |engine| {
        engine.env_remove("WRENSMITH_ENGINE_LOG");
    })?;
    let running = let_in(process)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    let parts = [
        "village::Goblin",
        "not there",
        "cannot be read",
        "Scene7",
        "outside",
    ];
    let mut told = Vec::new();
    while told.len() < parts.len() {
        let heard = running.hear_problem("");
        let Ok(Event::Problem { file, text, .. }) = heard else {
            return Err(format!("only {told:#?}").into());
        };
        let file = file.map_or_else(String::new, |file| file.as_str().to_owned());
        // A computer that draws with its processor says that too.
        if !text.as_str().contains("processor") {
            told.push(format!("{file}: {}", text.as_str()));
        }
    }
    let told = told.join("\n");
    for part in parts {
        assert!(told.contains(part), "nothing about {part:?} in\n{told}");
    }
    for file in [
        "assets/a.bsn: ",
        "assets/models/none.gltf: ",
        "assets/models/bad.gltf: ",
    ] {
        assert!(told.contains(file), "nothing about {file:?} in\n{told}");
    }
    running
        .engine
        .ask(wrensmith_link::message::End {}, LONG)
        .wait()?;
    let (_, log) = running.process.finish()?;
    let log = log.join("\n");
    for content in ["Goblin", "bad.gltf", "secret"] {
        assert!(
            !log.contains(content),
            "{content} of the project is in the log:\n{log}"
        );
    }
    Ok(())
}

/// Dropping an answer takes the question back, and the next question gets its own.
#[test]
fn a_question_that_is_taken_back_does_not_hold_up_the_next() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    project.write("assets/large.bsn", deep_scene(5000)?)?;
    project.write("assets/green.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    let question = LoadScene {
        scene: scene("assets/large.bsn"),
    };
    drop(running.engine.ask(question, LONG));
    running.load("assets/green.bsn")?;
    running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    Ok(())
}

/// The app takes back `CloseProject` while the engine still reads a scene for another question.
#[test]
fn a_question_that_is_taken_back_while_it_waits_changes_nothing() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    project.write("assets/large.bsn", deep_scene(5000)?)?;
    project.write("assets/green.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    let question = LoadScene {
        scene: scene("assets/large.bsn"),
    };
    let large = running.engine.ask(question, LONG);
    drop(running.engine.ask(CloseProject::default(), LONG));
    large.wait()?;
    running.load("assets/green.bsn")?;
    Ok(())
}

/// The reader of scenes says this only in the log of its library, which has to reach the user.
#[test]
fn what_the_reader_of_scenes_warns_of_reaches_the_user() -> Outcome {
    let project = Project::new()?;
    project.write("assets/a.bsn", format!("#Bent {TRANSFORM} {{ size: 3 }}"))?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    let Event::Problem { reason, .. } = running.hear_problem("size")? else {
        return Err("no problem".into());
    };
    assert_eq!(
        reason.map(|reason| reason.code),
        Some(ReasonCode::ValueRefused)
    );
    Ok(())
}

#[test]
fn what_is_no_component_is_told_and_changes_nothing() -> Outcome {
    let project = Project::new()?;
    let scene = format!(
        "#A {TRANSFORM} glam::Vec3 {{ x: 1.0 }}
        bevy_camera::clear_color::ClearColor(bevy_color::color::Color::Srgba(
            bevy_color::srgba::Srgba {{ red: 1.0, green: 0.0, blue: 0.0, alpha: 1.0 }}))"
    );
    project.write("assets/a.bsn", scene)?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    let Event::Problem { reason, .. } = running.hear_problem("no components")? else {
        return Err("no problem".into());
    };
    let expected = Reason::new(ReasonCode::NotComponents)
        .with("bevy_camera::clear_color::ClearColor")
        .with("glam::Vec3");
    assert_eq!(reason, Some(expected));
    // The axes of the grid cross in the middle of the view, and one of them is red.
    running.change(vec![ViewChange::Helper {
        kind: HelperKind::Grid,
        shown: false,
    }])?;
    let input = running.engine.input(view(64, 64, 1.0));
    let picture = running.wait_for_picture(input, |_| true)?;
    assert!(!is_red(middle(&picture)), "it changed the background");
    running.settle()?;
    for news in running.all_news()? {
        // Without a graphics card the engine tells that too, and names no file.
        let is_about_file = matches!(news, News::Event(Event::Problem { file: Some(_), .. }));
        assert!(!is_about_file, "it is told once: {news:?}");
    }
    Ok(())
}
