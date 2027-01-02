// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add something" in each of its states.

use std::fs;
use std::path::Path;

use gpui_kit::test::{TestEventExt, TestWindowExt};
use gpui_kit::{MouseButton, point};

use crate::frame::type_keys;
use crate::messages::Made;
use crate::projects::Scene;
use crate::sample;
use crate::scenes::{HUT, game, open, pointer, show, wait_for_the_picture};

/// Models of a project, one with a name that is too long for its place.
const MODELS: [&str; 6] = [
    "creatures/fast_creature",
    "creatures/slow_creature",
    "creatures/the_oldest_creature_of_the_island",
    "plants/cactus",
    "plants/pine",
    "rocks/rock_large",
];

pub(crate) fn draw_all(to: &Path) -> Made {
    let scenes = [
        ("island.bsn", HUT),
        ("levels/cave.bsn", HUT),
        ("flat.bsn", "#Eye bevy_camera::components::Camera2d"),
    ];
    let (desk, folder) = game("wrensmith_engine", &scenes)?;
    write_models(&folder)?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.has_view = true;
    let window = scene.window().ok_or("no window")?;
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    scene.draw("add", to)?;
    scene.draw_strong("add", to)?;
    type_keys(&mut scene.cx, window, "left down");
    scene.draw("add-in-the-groups", to)?;
    type_keys(
        &mut scene.cx,
        window,
        "left down down down right right right",
    );
    scene.draw("add-from-the-project", to)?;
    type_keys(&mut scene.cx, window, "c a");
    scene.draw("add-search", to)?;
    scene.draw_strong("add-search", to)?;
    type_keys(&mut scene.cx, window, "x x");
    scene.draw("add-nothing", to)?;
    type_keys(&mut scene.cx, window, "escape");
    type_keys(&mut scene.cx, window, "escape");
    for keys in ["l a m p enter", "p i n e enter"] {
        scene.run("scene::Add", None)?;
        scene.wait_for("add")?;
        scene.settle()?;
        type_keys(&mut scene.cx, window, keys);
        scene.wait("the end of the window", &|window| {
            window.try_find("add").is_none()
        })?;
        scene.settle()?;
    }
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    scene.draw("add-used-lately", to)?;
    type_keys(&mut scene.cx, window, "escape");
    here(&mut scene, to)?;
    show(&mut scene, "flat.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    scene.draw("add-flat", to)?;
    drop(scene);
    small(to)
}

/// A right click beside the middle of the view, and what comes there.
fn here(scene: &mut Scene, to: &Path) -> Made {
    scene.settle()?;
    let window = scene.window().ok_or("no window")?;
    pointer(scene, |window, cx| {
        let view = window.find("view").bounds();
        let at = view.center() + point(view.size.width * -0.15, view.size.height * 0.2);
        window.pointer_move(at, None, cx);
        window.pointer_down(at, MouseButton::Right, cx);
        window.pointer_up(at, MouseButton::Right, cx);
    })?;
    // The menu belongs to the system, so this does what its item does.
    scene.run("scene::AddHere", None)?;
    scene.wait_for("add")?;
    scene.draw_usual("add-here", to)?;
    type_keys(&mut scene.cx, window, "c u b enter");
    scene.wait("the end of the window", &|window| {
        window.try_find("add").is_none()
    })?;
    scene.settle()?;
    scene.draw_usual("added-here", to)
}

fn write_models(folder: &Path) -> Made {
    let models = folder.join("assets");
    fs::create_dir_all(models.join("models"))?;
    sample::write_cube(&models, [0.3, 0.6, 0.2])?;
    for model in MODELS {
        let file = models.join("models").join(format!("{model}.gltf"));
        fs::create_dir_all(file.parent().ok_or("no folder")?)?;
        fs::write(file, "")?;
    }
    Ok(())
}

/// The smallest window with large text, where one button has the groups.
fn small(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_engine", &[("island.bsn", HUT)])?;
    write_models(&folder)?;
    let settings = desk.folders()?.settings().join("settings.toml");
    crate::desk::write(&settings, "interface.text_size = 200\n")?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.make_smallest()?;
    scene.run("scene::Add", None)?;
    scene.wait_for("add")?;
    scene.click("add-group")?;
    scene.settle()?;
    scene.draw_now("add-button", to)?;
    let window = scene.window().ok_or("no window")?;
    type_keys(&mut scene.cx, window, "down down down down enter");
    scene.draw("add-button-from-the-project", to)
}
