// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pictures of the view.

use std::thread;
use std::time::{Duration, Instant};

use wrensmith_link::app::{News, Picture};
use wrensmith_link::message::{Event, Input, InputNumber, ReasonCode};

use crate::ENGINE;
use crate::app_side::{
    AFTERWARDS, LONG, Outcome, QUIET, Running, is_green, is_red, middle, pixel, pointer, press,
    start, view,
};
use crate::project::{Project, TRANSFORM, deep_scene, flat_scene, write_cube};

fn has_size(picture: &Picture, width: u32, height: u32) -> bool {
    (picture.size().width(), picture.size().height()) == (width, height)
}

#[test]
fn a_flat_scene_and_one_with_depth_are_drawn() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    project.write("assets/deep.bsn", deep_scene(1)?)?;
    project.write("assets/flat.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(320, 200, 1.0));
    running.open(&project)?;
    running.load("assets/deep.bsn")?;
    let deep = running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    assert!(!is_red(pixel(&deep, 5, 5)), "the cube is in the middle");
    running.load("assets/flat.bsn")?;
    let flat = running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    // The square is 100 units wide, and one unit is one pixel.
    assert!(is_green(pixel(&flat, 160 - 49, 100 - 49)));
    assert!(!is_green(pixel(&flat, 160 - 52, 100)));
    // A window of the app would show what is behind a pixel that lets something through.
    assert!(
        flat.pixels()
            .chunks(4)
            .chain(deep.pixels().chunks(4))
            .all(|pixel| pixel[3] == 255)
    );
    Ok(())
}

#[test]
fn the_scale_of_the_screen_makes_the_scene_finer() -> Outcome {
    let project = Project::new()?;
    project.write("assets/flat.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    running.engine.input(view(640, 400, 2.0));
    running.open(&project)?;
    running.load("assets/flat.bsn")?;
    let fits = |picture: &Picture| is_green(middle(picture));
    let picture = running.wait_for_picture(InputNumber::default(), fits)?;
    assert!(
        is_green(pixel(&picture, 320 - 98, 200)),
        "100 units are 200 pixels"
    );
    assert!(!is_green(pixel(&picture, 320 - 103, 200)));
    let input = running.engine.input(view(640, 400, 1.0));
    let picture = running.wait_for_picture(input, |_| true)?;
    assert!(
        !is_green(pixel(&picture, 320 - 98, 200)),
        "the scale changes by itself"
    );
    Ok(())
}

#[test]
fn every_size_works_from_the_next_picture_on() -> Outcome {
    let project = Project::new()?;
    project.write("assets/flat.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    running.engine.input(view(16, 16, 1.0));
    running.open(&project)?;
    running.load("assets/flat.bsn")?;
    running.wait_for_picture(InputNumber::default(), |picture| is_green(middle(picture)))?;
    let sizes = [
        (1, 1),
        (1, 300),
        (300, 1),
        (63, 65),
        (1280, 800),
        (8192, 3),
        (3, 8192),
        (3840, 2160),
        (7, 7),
    ];
    for (width, height) in sizes {
        let input = running.engine.input(view(width, height, 1.0));
        let first = running.wait_for_picture(input, |_| true)?;
        assert!(has_size(&first, width, height), "{width} by {height}");
        assert!(
            is_green(middle(&first)),
            "{width} by {height}: {:?}",
            middle(&first)
        );
    }
    Ok(())
}

#[test]
fn no_picture_is_torn_while_the_size_changes() -> Outcome {
    let project = Project::new()?;
    // It is larger than every view, so each picture has one colour.
    let scene = flat_scene([0.0, 0.8, 0.0]).replace("100.0", "5000.0");
    project.write("assets/flat.bsn", scene)?;
    let running = start(ENGINE)?;
    running.engine.input(view(400, 300, 1.0));
    running.open(&project)?;
    running.load("assets/flat.bsn")?;
    let mut last =
        running.wait_for_picture(InputNumber::default(), |picture| is_green(middle(picture)))?;
    // A person drags for a second, and a slow computer gets longer. How many pictures come is up
    // to the computer, and each one has to be right.
    let (mut seen, mut step, start) = (0, 0, Instant::now());
    let mut size = (0, 0);
    let mut input = InputNumber::default();
    while step < 200 || (seen < 5 && start.elapsed() < LONG) {
        // Back and forth, one pixel after the other.
        let along = (step % 400_u32).min(400 - step % 400);
        size = (400 + along * 7, 300 + along * 3);
        input = running.engine.input(view(size.0, size.1, 1.0));
        step += 1;
        thread::sleep(Duration::from_millis(5));
        while let Some(picture) = running.engine.picture() {
            check_whole(&picture, &last);
            seen += 1;
            last = picture;
        }
    }
    println!("{seen} pictures in {step} steps and {:?}", start.elapsed());
    assert!(seen >= 5, "only {seen} pictures came in {step} steps");
    // A fast computer has shown the last size already.
    if last.input() < input {
        let end = running.wait_for_picture(input, |_| true)?;
        check_whole(&end, &last);
        last = end;
    }
    assert!(has_size(&last, size.0, size.1), "{:?}", last.size());
    Ok(())
}

/// The picture is green all over, and not older than the last one.
fn check_whole(picture: &Picture, last: &Picture) {
    assert!(picture.input() >= last.input(), "they keep their order");
    let first = &picture.pixels()[..4];
    assert!(is_green(middle(picture)), "{:?}", middle(picture));
    let whole = picture.pixels().chunks(4).all(|pixel| pixel == first);
    assert!(whole, "a picture of {:?} is torn", picture.size());
}

#[test]
fn a_still_view_sends_nothing() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    project.write("assets/deep.bsn", deep_scene(9)?)?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(320, 200, 1.0));
    running.open(&project)?;
    running.load("assets/deep.bsn")?;
    running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    running.settle()?;
    stays_still(&running)?;
    for step in 0..50_u8 {
        running.engine.input(pointer(f32::from(step), 10.0));
        thread::sleep(Duration::from_millis(5));
    }
    stays_still(&running)
}

/// The engine draws nothing while nothing happens, and only what belongs to one input after that.
///
/// The numbers of the pictures tell how many were drawn, however slow they are.
fn stays_still(running: &Running) -> Outcome {
    thread::sleep(QUIET);
    let touch = running.touch()?;
    assert_eq!(touch.before, 0, "nothing changed in this view");
    assert!(touch.after <= AFTERWARDS, "{} pictures more", touch.after);
    Ok(())
}

#[test]
fn nothing_is_drawn_before_the_view_has_a_size() -> Outcome {
    let project = Project::new()?;
    project.write("assets/flat.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    running.load("assets/flat.bsn")?;
    running.engine.input(Input::Focus { has: true });
    thread::sleep(QUIET);
    assert!(running.engine.picture().is_none(), "it was drawn before");
    let size = running.engine.input(view(100, 100, 1.0));
    running.wait_for_picture(size, |picture| is_green(middle(picture)))?;
    // The number holds on a slow computer too, where an earlier picture would come after that look.
    let shows = format!(" shows={}", size.get());
    let line = running.process.wait_for_line(&shows)?;
    assert!(line.contains(" first=1 "), "{line}");
    Ok(())
}

/// An app that takes no pictures for a while gets the newest one, and the engine goes on.
#[test]
fn an_app_that_does_not_look_gets_the_newest_picture() -> Outcome {
    let running = start(ENGINE)?;
    running.engine.input(view(1920, 1080, 1.0));
    let mut last = running.engine.input(press(true));
    for step in 0..100 {
        last = running.engine.input(press(step % 2 == 0));
        thread::sleep(Duration::from_millis(5));
    }
    running.wait_for_picture(last, |_| true)?;
    Ok(())
}

/// Lights, shadows, a text and a sprite let Bevy work out more in each round.
#[test]
fn a_still_scene_with_a_bit_of_everything_rests() -> Outcome {
    let light = |kind: &str| {
        format!(
            "-- #Light {TRANSFORM} {{ translation: glam::Vec3 {{ x: 1.0, y: 3.0, z: 4.0 }} }}
            bevy_light::{kind} {{ shadow_maps_enabled: true }}"
        )
    };
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    let scene = format!(
        "bevy_ecs::hierarchy::Children [
            #Camera bevy_camera::components::Camera3d
            {TRANSFORM} {{ translation: glam::Vec3 {{ x: 0.0, y: 0.0, z: 6.0 }} }}
            -- #Cube {TRANSFORM}
            bevy_world_serialization::components::WorldAssetRoot(\"models/cube.gltf#Scene0\")
            -- #Text {TRANSFORM} bevy_sprite::text2d::Text2d(\"a\")
            -- #Sprite {TRANSFORM} bevy_sprite::sprite::Sprite
            {} {} {}
        ]",
        light("directional_light::DirectionalLight"),
        light("point_light::PointLight"),
        light("spot_light::SpotLight"),
    );
    project.write("assets/a.bsn", scene)?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(320, 200, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    // So much light makes the red cube pale.
    running.wait_for_picture(size, |picture| middle(picture)[0] > 200)?;
    running.settle()?;
    stays_still(&running)?;
    for news in running.all_news()? {
        let News::Event(Event::Problem { reason, .. }) = news else {
            continue;
        };
        let code = reason.map(|reason| reason.code);
        // A computer without a graphics card hears that at the start.
        assert_eq!(code, Some(ReasonCode::DrawnByTheProcessor));
    }
    Ok(())
}
