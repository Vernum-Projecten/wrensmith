// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pictures come on a way of their own, and only the newest waits.

use wrensmith_link::app::{Picture, Pulse};
use wrensmith_link::message::{Input, PixelSize, ViewSize};

use crate::questions::Game;
use crate::stand_in::{colour, meet, within};
use crate::{LONG, Outcome};

fn is_whole(picture: &Picture) -> bool {
    let bytes = u64::from(picture.size().width()) * u64::from(picture.size().height()) * 4;
    let colour = colour(picture.input());
    u64::try_from(picture.pixels().len()) == Ok(bytes)
        && picture.pixels().iter().all(|byte| *byte == colour)
}

#[test]
fn a_view_that_changes_all_the_time_only_shows_whole_pictures() -> Outcome {
    let (engine, _process) = meet(Pulse::default())?;
    let sizes = [(1280, 800), (3, 5), (1921, 1081), (3200, 2000), (640, 480)];
    let mut last = 0;
    for (width, height) in sizes.into_iter().cycle().take(40) {
        let pixels = PixelSize::new(width, height).ok_or("a size")?;
        let size = ViewSize::new(pixels, 1.0).ok_or("a scale")?;
        let number = engine.input(Input::View { size });
        // The picture of this input comes, and nothing older after it.
        loop {
            let picture = within(LONG, engine.next_picture())
                .flatten()
                .ok_or("a picture")?;
            assert!(is_whole(&picture), "{picture:?}");
            assert!(picture.number() > last);
            last = picture.number();
            if picture.input() == number {
                assert_eq!(picture.size(), pixels);
                break;
            }
        }
    }
    Ok(())
}

#[test]
fn pictures_that_nobody_takes_stop_neither_the_engine_nor_the_messages() -> Outcome {
    const MANY: u64 = 60;
    let game = Game::new()?;
    let (engine, _process) = meet(Pulse::default())?;
    let pixels = PixelSize::new(3200, 2000).ok_or("a size")?;
    let size = ViewSize::new(pixels, 1.0).ok_or("a scale")?;
    engine.input(Input::View { size });
    for number in 0..MANY {
        engine.input(Input::Focus {
            has: number % 2 == 0,
        });
    }
    // The answer comes after all of them were drawn.
    game.open(&engine).wait()?;
    let newest = loop {
        let picture = within(LONG, engine.next_picture())
            .flatten()
            .ok_or("a picture")?;
        if picture.input().get() == MANY + 1 {
            break picture;
        }
    };
    assert!(is_whole(&newest));
    assert_eq!(engine.picture(), None, "nothing newer was made");
    Ok(())
}
