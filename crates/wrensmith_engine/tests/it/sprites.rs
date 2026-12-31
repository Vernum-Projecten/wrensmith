// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Several sprites at once, which Bevy 0.20.1 gets wrong with DirectX 12.

use wrensmith_link::message::{Event, Reason, ReasonCode};

use crate::ENGINE;
use crate::app_side::{Outcome, Process, is_green, is_red, let_in, middle, pixel, start, view};
use crate::project::{Project, flat_scene, place, sprite};

const RED: [f32; 3] = [0.9, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 0.9, 0.0];

/// The newest Bevy that is known to draw sprites wrong.
const WRONG_BEVY: &str = "0.20.1";

/// The newest naga that is known to have the fault behind it.
const WRONG_NAGA: &str = "30.0.2";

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

#[test]
#[cfg_attr(not(windows), ignore = "only Windows has DirectX 12")]
fn the_user_hears_what_directx_12_draws_wrong() -> Outcome {
    let project = Project::new()?;
    let second = format!(
        "#Right {} {}",
        sprite(GREEN, 50.0, 50.0),
        place(75.0, 0.0, 1.0)
    );
    project.write("assets/a.bsn", format!("{} -- {second}", flat_scene(RED)))?;
    let running = let_in(Process::start(ENGINE, |engine| {
        engine.env("WGPU_BACKEND", "dx12");
    })?)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    let Event::Problem { reason, .. } =
        running.hear_problem("This computer draws with DirectX 12")?
    else {
        return Err("no problem".into());
    };
    assert_eq!(reason, Some(Reason::new(ReasonCode::WrongWithDirectX12)));
    Ok(())
}

/// Fails with the first newer Bevy or naga, so that nobody forgets the test above and the message.
#[test]
fn the_fault_with_directx_12_is_looked_at_with_each_new_version() {
    let lock = include_str!("../../../../Cargo.lock").replace('\r', "");
    let has = |name: &str, version: &str| {
        lock.contains(&format!("name = \"{name}\"\nversion = \"{version}\"\n"))
    };
    // The interface has a naga of its own, so there can be two.
    assert!(
        has("naga", WRONG_NAGA),
        "Bevy has a newer naga, and 31.0.0 has the repair. Take `ignore` away from \
         `sprites_stand_beside_each_other` and run it on Windows. When it passes, remove this test, \
         `scene/directx.rs` with its `ReasonCode`, and the words of the app. When it does not, write the \
         new version here."
    );
    assert!(
        has("bevy", WRONG_BEVY) && has("bevy_sprite_render", WRONG_BEVY),
        "Bevy is newer, with the old naga. Take `ignore` away from `sprites_stand_beside_each_other` and \
         run it on Windows. When it passes, take the sprites out of the message, which still holds for \
         models that change their shape and for outlines. Then write the new version here."
    );
}
