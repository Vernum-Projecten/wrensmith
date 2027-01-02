// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small picture of what the selected camera sees.

use std::time::{Duration, Instant};

use wrensmith_desk::Unsaved;
use wrensmith_link::app::Picture;
use wrensmith_link::message::{
    Input, InputNumber, PixelArea, PixelSize, SceneEdit, Select, SelectHow, SelectWhat,
    ThingNumber, ViewSize,
};

use crate::ENGINE;
use crate::app_side::{LONG, Outcome, Running, is_green, is_red, middle, pixel, start, wait_until};
use crate::desk::{self, App};
use crate::project::{Project, deep_scene, scene, write_cube};
use crate::tools::SCENE;

fn view(width: u32, height: u32, area: PixelArea) -> Input {
    let size = PixelSize::new(width, height).and_then(|pixels| ViewSize::new(pixels, 1.0));
    let size = size.expect("a size").with_camera(Some(area));
    Input::View { size }
}

fn area(left: u32, top: u32, width: u32, height: u32) -> PixelArea {
    PixelArea::new(left, top, PixelSize::new(width, height).expect("a size"))
}

/// Whether the small picture is there: the red cube in its middle, and the green of the camera around it.
fn has_small(picture: &Picture, of: PixelArea) -> bool {
    let (right, below) = (of.left + of.size.width(), of.top + of.size.height());
    let corners = [(of.left, of.top), (right - 1, below - 1)];
    let middle = pixel(
        picture,
        of.left + of.size.width().div_euclid(2),
        of.top + of.size.height().div_euclid(2),
    );
    is_red(middle)
        && corners
            .iter()
            .all(|(x, y)| is_green(pixel(picture, *x, *y)))
}

fn select(running: &Running, things: Vec<ThingNumber>) -> Outcome {
    running.select(SelectWhat::Things(things), SelectHow::Only)?;
    Ok(())
}

#[test]
fn the_selected_camera_shows_what_it_sees_in_its_part_of_the_view() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    let green = "bevy_camera::camera::Camera { clear_color: \
                 bevy_camera::clear_color::ClearColorConfig::Custom(bevy_color::color::Color::Srgba( \
                 bevy_color::srgba::Srgba { red: 0.0, green: 0.8, blue: 0.0, alpha: 1.0 })) }";
    let scene = deep_scene(1)?;
    let scene = scene.replace("#Camera", &format!("#Camera {green}"));
    project.write(SCENE, scene)?;
    let running = start(ENGINE)?;
    let first = area(8, 220, 192, 108);
    let size = running.engine.input(view(640, 400, first));
    running.open(&project)?;
    running.load(SCENE)?;
    let picture = running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    assert!(!has_small(&picture, first), "nothing is selected");

    let (camera, cube) = (ThingNumber(1), ThingNumber(3));
    select(&running, vec![camera])?;
    let picture = running.wait_for_picture(size, |picture| has_small(picture, first))?;
    assert!(is_red(middle(&picture)), "the view goes on");
    let beside = pixel(&picture, first.left + first.size.width(), first.top);
    assert!(!is_green(beside), "it ends where its part does");

    // The place and the size change with the window, and no picture has it somewhere else.
    for (width, height, part) in [
        (900, 500, area(8, 300, 300, 169)),
        (700, 420, area(40, 290, 200, 112)),
    ] {
        let size = running.engine.input(view(width, height, part));
        running.wait_for_picture(size, |picture| has_small(picture, part))?;
    }
    let part = area(40, 290, 200, 112);
    select(&running, vec![cube])?;
    running.wait_for_picture(InputNumber::default(), |picture| !has_small(picture, part))?;
    select(&running, vec![camera])?;
    running.wait_for_picture(InputNumber::default(), |picture| has_small(picture, part))?;
    // Nobody knows which one is meant.
    select(&running, vec![camera, cube])?;
    running.wait_for_picture(InputNumber::default(), |picture| !has_small(picture, part))?;
    select(&running, vec![camera])?;
    running.wait_for_picture(InputNumber::default(), |picture| has_small(picture, part))?;
    // One that lies over an edge has no place.
    let size = running
        .engine
        .input(view(700, 420, area(600, 290, 200, 112)));
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    running.settle()?;
    Ok(())
}

/// The camera asks for more samples than many graphics cards have. On such a card wgpu would end the engine for that.
#[test]
fn the_camera_goes_away_and_comes_back_while_its_picture_is_drawn() -> Outcome {
    let parts = "#Camera bevy_render::view::Msaa::Sample8 bevy_camera::camera::Camera { clear_color: \
                 bevy_camera::clear_color::ClearColorConfig::Custom(bevy_color::color::Color::Srgba( \
                 bevy_color::srgba::Srgba { red: 0.0, green: 0.8, blue: 0.0, alpha: 1.0 })) }";
    let app = App::with(&deep_scene(1)?.replace("#Camera", parts))?;
    let drawing = app.draws()?;
    app.wait_for_view()?;
    let part = area(8, 220, 192, 108);
    let waits = |what: &str, is_there: bool| {
        wait_until(what, || {
            let size = drawing.engine.input(view(640, 400, part));
            drawing.wait_for_input(size)?;
            let size = drawing.engine.input(view(640, 400, part));
            let picture = drawing.picture_of(size)?;
            Ok(is_green(pixel(&picture, 10, 222)) == is_there)
        })
    };
    let camera = ThingNumber(1);
    let select = || {
        let question = Select {
            scene: scene(desk::SCENE),
            what: SelectWhat::Things(vec![camera]),
            how: SelectHow::Only,
        };
        drawing.engine.ask(question, desk::LONG).wait()
    };
    select()?;
    waits("the small picture", true)?;
    let things = vec![camera];
    app.edit(SceneEdit::Remove { things })?;
    waits("no picture of a camera that is gone", false)?;
    app.undo()?;
    wait_until("the camera again", || Ok(select().is_ok()))?;
    waits("the small picture again", true)?;
    app.opened
        .close_scene(scene(desk::SCENE), Unsaved::Keep)
        .wait()?;
    drawing.settle()?;
    let ended = drawing.process.child.borrow_mut().try_wait()?;
    assert!(ended.is_none(), "the engine goes on");
    Ok(())
}

/// How long a picture takes with the small one and without, while the view turns.
///
/// ```text
/// cargo test --release -p wrensmith_engine --test it -- --ignored --nocapture small_camera::
/// ```
#[test]
#[ignore = "it has nothing to fail for"]
fn what_the_small_picture_costs() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.3, 0.1])?;
    let sky = "--\n#Sky bevy_light::atmosphere::Atmosphere";
    let asks = "#Camera bevy_pbr::atmosphere::AtmosphereSettings \
                bevy_light::probe::AtmosphereEnvironmentMapLight";
    for (name, cubes, has_sky) in [
        ("400", 400, false),
        ("400 and a sky", 400, true),
        ("5000", 5000, false),
        ("5000 and a sky", 5000, true),
    ] {
        let mut scene = deep_scene(cubes)?;
        if has_sky {
            scene = format!("{}{sky}", scene.replace("#Camera", asks));
        }
        project.write(SCENE, scene)?;
        let running = start(ENGINE)?;
        // The small one is as large as on a fine screen.
        let part = area(16, 1000, 600, 338);
        running.engine.input(view(2468, 1512, part));
        running.open(&project)?;
        running.load(SCENE)?;
        running.settle()?;
        for (what, things) in [
            ("without", vec![ThingNumber(2)]),
            ("with", vec![ThingNumber(1)]),
            ("without again", vec![ThingNumber(2)]),
            ("with again", vec![ThingNumber(1)]),
        ] {
            select(&running, things)?;
            running.settle()?;
            let (began, mut pictures) = (Instant::now(), 0_u32);
            let mut height = 1000;
            while began.elapsed() < Duration::from_secs(4) {
                // Another place for the small one is a new picture, and the view itself stays as it is.
                height = if height == 1000 { 1001 } else { 1000 };
                let input = view(2468, 1512, area(16, height, 600, 338));
                let input = running.engine.input(input);
                let end = Instant::now() + LONG;
                while Instant::now() < end {
                    if let Some(picture) = running.engine.picture()
                        && picture.input() >= input
                    {
                        pictures += 1;
                        break;
                    }
                    std::thread::yield_now();
                }
            }
            let each = began.elapsed() / pictures.max(1);
            println!("{name}, {what}: {each:.1?} for each picture");
        }
    }
    Ok(())
}
