// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How smooth a drag of many things is, with the desk of the app and the real engine.
//!
//! ```text
//! cargo test --release -p wrensmith_engine --test it -- --ignored --nocapture drag_speed::
//! ```
//!
//! The numbers belong to the computer and to what else it does, so nothing is judged here. Write the
//! load beside them.

use std::collections::VecDeque;
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_desk::News;
use wrensmith_link::message::{
    CameraMove, CameraStand, ChangeView, HandleTool, ListSteps, MoveCamera, Position, Select,
    SelectHow, SelectWhat, StepNumber, ThingNumber, ViewChange,
};

use crate::app_side::{Outcome, pointer, view};
use crate::desk::{App, Drawing, LONG, SCENE, button};
use crate::measure::spread;
use crate::project::{deep_scene, scene};

/// The things in the scene.
const THINGS: usize = 5000;

/// How long each drag goes on.
const DRAG: Duration = Duration::from_secs(5);

/// A mouse tells its place 120 times a second.
const BETWEEN: Duration = Duration::from_micros(8_333);

/// The arrow of X, which stands to the right of the middle.
const HANDLE: (f32, f32) = (1390.0, 800.0);

#[test]
#[ignore = "it has nothing to fail for"]
fn drags_of_many_things() -> Outcome {
    let app = App::with(&deep_scene(5000)?)?;
    let drawing = app.draws()?;
    let engine = &drawing.engine;
    engine.input(view(2560, 1600, 2.0));
    app.wait_for_view()?;
    let changes = vec![ViewChange::Tool(HandleTool::Move)];
    engine.ask(ChangeView { changes, number: 0 }, LONG).wait()?;
    let place = |x, y, z| Position::new(x, y, z).ok_or("a place");
    let to = CameraMove::Stand(CameraStand {
        at: place(0.0, 90.0, 90.0)?,
        target: place(0.0, 0.0, 0.0)?,
    });
    engine.ask(MoveCamera { to, number: 0 }, LONG).wait()?;
    let select = |what| {
        let question = Select {
            scene: scene(SCENE),
            what,
            how: SelectHow::Only,
        };
        engine.ask(question, LONG).wait()
    };
    // The camera and the sun of the scene come before the cubes.
    let all = select(SelectWhat::All)?.things;
    let cubes: Vec<ThingNumber> = all.into_iter().filter(|thing| thing.0 > 2).collect();
    println!("{THINGS} things, 2560 by 1600, the middle one of the times");
    for count in [1, 1000, THINGS] {
        // From the middle, so that the handles are in the view.
        let some = cubes[(THINGS - count).div_euclid(2)..][..count].to_vec();
        select(SelectWhat::Things(some))?;
        let to = CameraMove::Selection;
        engine.ask(MoveCamera { to, number: 0 }, LONG).wait()?;
        for round in 1..=3 {
            let there = engine.input(pointer(HANDLE.0, HANDLE.1));
            drawing.wait_for_input(there)?;
            // Bevy brings in some things a little later.
            thread::sleep(Duration::from_secs(3));
            println!("{count} things, round {round}");
            drag(&app, &drawing)?;
        }
    }
    Ok(())
}

fn newest_step(app: &App) -> Outcome<Option<StepNumber>> {
    let question = ListSteps {
        scene: scene(SCENE),
        from: 0,
        most: 1,
    };
    let steps = app.opened.ask(question).wait()?.steps;
    Ok(steps.first().map(|step| step.step))
}

fn drag(app: &App, drawing: &Drawing) -> Outcome {
    let engine = &drawing.engine;
    let press = engine.input(button(true));
    app.opened.drag_begins(press, false);
    let (mut sent, mut times) = (VecDeque::new(), Vec::new());
    let (mut pictures, mut number) = (0.0_f64, 0.0_f32);
    // The pictures that show no newer place of the pointer than the one before.
    let (mut again, mut newest) = (0.0_f64, None);
    let began = Instant::now();
    let mut next = began;
    while began.elapsed() < DRAG {
        if Instant::now() >= next {
            next += BETWEEN;
            number += 1.0;
            // Back and forth, so that the things stay in the view.
            let way = 150.0 * (number / 60.0).sin();
            let input = engine.input(pointer(HANDLE.0 + way, HANDLE.1));
            sent.push_back((input, Instant::now()));
        }
        if let Some(picture) = engine.picture() {
            pictures += 1.0;
            if newest == Some(picture.input()) {
                again += 1.0;
            }
            newest = Some(picture.input());
            while let Some((_, at)) = sent.pop_front_if(|(input, _)| *input <= picture.input()) {
                times.push(at.elapsed());
            }
        }
        thread::sleep(Duration::from_micros(500));
    }
    let took = began.elapsed().as_secs_f64();
    let before = newest_step(app)?;
    let let_go = Instant::now();
    engine.input(button(false));
    app.opened.let_go(press);
    while app.news.now() != Some(News::DragOver) {
        assert!(let_go.elapsed() < LONG, "the drag never ends");
        thread::sleep(Duration::from_millis(1));
    }
    let edited = let_go.elapsed();
    assert_ne!(newest_step(app)?, before, "a drag moved nothing");
    let undo = Instant::now();
    app.undo()?;
    println!("  pictures a second   {:.0}", pictures / took);
    println!(
        "  without a new place {again:.0} of {pictures:.0}, for {number:.0} places of the pointer"
    );
    println!("  pointer to picture  {}", spread(&mut times));
    println!("  release to edit     {edited:.1?}");
    println!("  undo                {:.1?}", undo.elapsed());
    Ok(())
}
