// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with the files of the game.

use std::error::Error;
use std::path::Path;
use std::time::Duration;

use gpui_kit::test::{TestEventExt, TestQueryExt};
use gpui_kit::{MouseButton, Role, Window};

use crate::desk;
use crate::frame::type_keys;
use crate::projects::Scene;
use crate::scenes::{game, open, pointer, show, wait_for_the_picture};

type Made = Result<(), Box<dyn Error>>;

const SCENE: &str = "
    #Ground
    bevy_transform::components::transform::Transform
    Model(\"creatures/fast_creature.glb\")
";

const FILES: [&str; 14] = [
    "creatures/animations/walk.gltf",
    "creatures/sounds/growl.ogg",
    "creatures/textures/scales.png",
    "creatures/textures/eyes.png",
    "creatures/creature.blend",
    "creatures/fast_creature.glb",
    "creatures/forager.glb",
    "creatures/scales_red.png",
    "creatures/slow_creature.glb",
    "plants/trees/oak.glb",
    "plants/trees/autumn/oak_autumn.glb",
    "plants/textures/oak_bark.png",
    "sounds/oak_falls.ogg",
    "fonts/title.ttf",
];

/// Draws the panel as pictures and as a list, when a search finds something and nothing, and without room.
pub(crate) fn draw_all(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_stand_in", &[("island.bsn", SCENE)])?;
    for (place, file) in FILES.iter().enumerate() {
        desk::write(&folder.join("assets").join(file), &"x".repeat(place * 900))?;
    }
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    press_on(&mut scene, "creatures, 9 files")?;
    for _ in 0..6 {
        scene.run("panel::Taller", None)?;
    }
    press_on(&mut scene, "fast_creature.glb")?;
    // The app reads the scenes in the background, and the line at the bottom is no element that a test finds.
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(20));
        scene.settle()?;
    }
    scene.draw_usual("assets", to)?;
    scene.click("asset-look")?;
    scene.draw_now("assets-view-menu", to)?;
    keys(&mut scene, "down enter")?;
    scene.draw_usual("assets-list", to)?;
    for (look, name) in [
        ("Compact", "assets-compact"),
        ("Pictures", ""),
        ("Small", "assets-pictures-small"),
        ("Large", "assets-pictures-large"),
        ("Medium", ""),
        ("List", ""),
    ] {
        scene.click("asset-look")?;
        press_on(&mut scene, look)?;
        if !name.is_empty() {
            scene.draw_usual(name, to)?;
        }
    }
    scene.click("asset-look")?;
    press_on(&mut scene, "Sort by")?;
    scene.draw_now("assets-sort-menu", to)?;
    keys(&mut scene, "escape escape")?;
    scene.draw_strong("assets-list", to)?;
    press_on(&mut scene, "forager.glb")?;
    keys(&mut scene, "d r a g o n")?;
    scene.draw_usual("assets-nothing", to)?;
    press_on(&mut scene, "assets, 15 files")?;
    press_on(&mut scene, "island.bsn")?;
    keys(&mut scene, "o a k")?;
    scene.draw_usual("assets-found", to)?;
    press_on(&mut scene, "creatures, 9 files")?;
    press_on(&mut scene, "fast_creature.glb")?;
    scene.make_smallest_at_200()?;
    let assets = serde_json::json!({ "panel": "assets" });
    scene.run("panel::Toggle", Some(assets))?;
    scene.wait_for("asset-view")?;
    scene.draw_now("assets-small", to)?;
    scene.run("panel::FillWindow", None)?;
    scene.draw_now("assets-small-full", to)?;
    scene.click("asset-view")?;
    scene.draw_now("assets-small-menu", to)?;
    keys(&mut scene, "escape")?;
    for (words, name) in [
        ("o a k", "assets-small-found"),
        ("z", "assets-small-nothing"),
    ] {
        scene.click("find-asset")?;
        keys(&mut scene, words)?;
        scene.draw_now(name, to)?;
    }
    let (desk, folder) = game("wrensmith_stand_in", &[])?;
    let mut scene = open(desk, &folder)?;
    scene.wait_for("no-files")?;
    scene.draw_usual("assets-none", to)
}

/// Draws the panel with each place that the bottom can have.
pub(crate) fn bottom(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_stand_in", &[("island.bsn", SCENE)])?;
    for (place, file) in FILES.iter().enumerate() {
        desk::write(&folder.join("assets").join(file), &"x".repeat(place * 900))?;
    }
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    press_on(&mut scene, "creatures, 9 files")?;
    for (action, name) in [
        ("panel::BelowMiddle", "bottom-assets-middle"),
        ("panel::BelowEverything", "bottom-assets-everything"),
        ("panel::BelowLeftAndMiddle", "bottom-assets-left"),
    ] {
        scene.run(action, None)?;
        scene.settle()?;
        scene.draw_usual(name, to)?;
    }
    Ok(())
}

/// Clicks a folder of the tree or a file.
fn press_on(scene: &mut Scene, name: &str) -> Made {
    let is_it = |window: &Window| {
        let mut all = window.find_all_by_label(name);
        all.retain(|one| {
            matches!(
                one.role(),
                Some(Role::TreeItem | Role::ListBoxOption | Role::MenuItem)
            )
        });
        // One click in the tree opens a folder. The scene stands in a tree of its own too.
        let row = if name.contains(", ") {
            Role::TreeItem
        } else {
            Role::ListBoxOption
        };
        all.sort_by_key(|one| one.role() != Some(row));
        all.into_iter().next()
    };
    scene.wait(name, &|window| is_it(window).is_some())?;
    pointer(scene, |window, cx| {
        if let Some(at) = is_it(window).map(|one| one.bounds().center()) {
            window.pointer_down(at, MouseButton::Left, cx);
            window.pointer_up(at, MouseButton::Left, cx);
        }
    })?;
    scene.settle()
}

fn keys(scene: &mut Scene, keys: &str) -> Made {
    let window = scene.window().ok_or("no window")?;
    type_keys(&mut scene.cx, window, keys);
    scene.settle()
}
