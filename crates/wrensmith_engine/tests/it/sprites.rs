// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Several sprites at once, which Bevy 0.20.1 gets wrong with DirectX 12.

use crate::ENGINE;
use crate::app_side::{Outcome, is_green, is_red, middle, pixel, start, view};
use crate::project::{Project, flat_scene, place, sprite};

const RED: [f32; 3] = [0.9, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 0.9, 0.0];

/// The newest Bevy that is known to have the fault.
const WRONG_UNTIL: &str = "0.20.1";

/// The runners of GitHub for Windows have no other way to draw than DirectX 12.
#[test]
#[cfg_attr(
    windows,
    ignore = "Bevy 0.20.1 loses sprites with DirectX 12: bevyengine/bevy#26509, our issue #241"
)]
fn sprites_stand_beside_each_other() -> Outcome {
    let project = Project::new()?;
    let right = format!(
        "#Right {} {}",
        sprite(GREEN, 50.0, 50.0),
        place(75.0, 0.0, 1.0)
    );
    let left = format!(
        "#Left {} {}",
        sprite(GREEN, 50.0, 50.0),
        place(-75.0, 0.0, 2.0)
    );
    let text = format!("{} -- {right} -- {left}", flat_scene(RED));
    project.write("assets/a.bsn", text)?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(200, 200, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    running.wait_for_picture(size, |picture| {
        is_red(middle(picture))
            && is_green(pixel(picture, 185, 100))
            && is_green(pixel(picture, 15, 100))
    })?;
    Ok(())
}

/// Fails with the first newer Bevy, so that nobody forgets the test above.
#[test]
fn the_fault_of_sprites_is_looked_at_with_each_new_bevy() {
    let lock = include_str!("../../../../Cargo.lock").replace('\r', "");
    let (_, bevy) = lock
        .split_once("name = \"bevy\"\nversion = \"")
        .expect("Bevy in the list of packages");
    let (version, _) = bevy.split_once('"').expect("the end of the version");
    assert_eq!(
        version, WRONG_UNTIL,
        "Bevy is newer. Take `ignore` away from `sprites_stand_beside_each_other` and run it on Windows. \
         When it passes, also remove this test and `scene/sprites.rs`, which warns the user. When it \
         does not, write the new version here."
    );
}
