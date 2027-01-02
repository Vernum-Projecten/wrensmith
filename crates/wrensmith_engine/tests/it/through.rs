// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looking through a camera of the scene, with the real engine and the desk of the app.

use std::cell::RefCell;
use std::time::Duration;

use wrensmith_link::app::News;
use wrensmith_link::message::{
    Amount, CameraMove, Event, HandleSpace, Input, MoveCamera, MoveThings, Point, ReadView,
    SceneAuthor, Scroll, ThingMove, ThingNumber, ViewState,
};

use crate::app_side::{Outcome, wait_until};
use crate::desk::{App, Drawing, LONG};
use crate::project::deep_scene;

const CAMERA: ThingNumber = ThingNumber(1);

fn go(drawing: &Drawing, to: CameraMove) -> Outcome<ViewState> {
    Ok(drawing
        .engine
        .ask(MoveCamera { to, number: 0 }, LONG)
        .wait()?)
}

fn wait_for(drawing: &Drawing, camera: Option<ThingNumber>) -> Outcome<ViewState> {
    let now = || drawing.engine.ask(ReadView {}, LONG).wait();
    wait_until("the camera", || Ok(now()?.through == camera))?;
    Ok(now()?)
}

fn is_near(one: &ViewState, other: &ViewState) -> bool {
    let (one, other) = (one.camera.at.get(), other.camera.at.get());
    one.iter()
        .zip(other)
        .all(|(one, other)| (one - other).abs() < 1e-2)
}

#[test]
fn a_move_of_the_view_is_a_step_of_the_scene_and_undo_takes_the_view_back() -> Outcome {
    let app = App::with(&deep_scene(1)?)?;
    let drawing = app.draws()?;
    app.wait_for_view()?;
    let saved = app.save()?;
    let amount = |by| Amount::new(by).ok_or("a number");
    go(
        &drawing,
        CameraMove::Pan {
            right: amount(40.0)?,
            up: amount(10.0)?,
        },
    )?;
    // The camera needs a moment for its way.
    std::thread::sleep(Duration::from_secs(1));
    let mine = wait_for(&drawing, None)?;

    go(&drawing, CameraMove::Through(CAMERA))?;
    let before = wait_for(&drawing, Some(CAMERA))?;
    go(
        &drawing,
        CameraMove::Pan {
            right: amount(200.0)?,
            up: amount(0.0)?,
        },
    )?;
    for _ in 0..3 {
        drawing.engine.input(Input::Wheel {
            by: Scroll::Lines {
                by: Point::new(0.0, -1.0).ok_or("a way")?,
            },
        });
    }
    // The app writes each of them, as one step.
    let last = RefCell::new(before);
    wait_until("the last move", || {
        while let Some(news) = drawing.engine.news() {
            if let News::Event(Event::CameraMoved {
                scene,
                camera,
                without_transform,
            }) = news
            {
                let by = ThingMove::To {
                    translation: camera.translation,
                    rotation: camera.rotation,
                    without_transform,
                };
                app.opened
                    .ask(MoveThings {
                        scene,
                        things: vec![camera.thing],
                        by,
                        space: HandleSpace::World,
                        author: SceneAuthor::Person,
                        gesture: Some(1),
                    })
                    .wait()?;
            }
        }
        let now = drawing.engine.ask(ReadView {}, LONG).wait()?;
        // It rests when nothing is new for a moment.
        std::thread::sleep(Duration::from_millis(300));
        let is_still = is_near(&now, &last.replace(now));
        Ok(is_still && !is_near(&now, &before))
    })?;
    assert_ne!(app.save()?, saved);
    app.undo()?;
    wait_until("the view back", || {
        let now = drawing.engine.ask(ReadView {}, LONG).wait()?;
        Ok(is_near(&now, &before) && now.through.is_some())
    })?;
    assert_eq!(app.save()?, saved, "one step");
    go(&drawing, CameraMove::Back {})?;
    let now = wait_for(&drawing, None)?;
    assert!(is_near(&now, &mine));
    Ok(())
}
