// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person finds without looking for it: the plus in the tree, the keys that run the game, when a new game can run,
//! and why a camera shows no small picture.

use std::path::Path;

use gpui_kit::test::{ElementSnapshot, TestEventExt, TestWindowExt};

use super::desk;
use super::projects::{Made, WAITS};
use super::scenes::{game, open, pointer, show, wait_for_the_picture};

const SCENE: &str = "bevy_ecs::name::Name(\"Game camera\") bevy_camera::components::Camera3d
--
#Sun bevy_light::directional_light::DirectionalLight
--
#Ground
";

pub(crate) fn draw_all(to: &Path) -> Made {
    // The engine that stands in says by this name that the first thing is a camera.
    let (desk, folder) = game("wrensmith_stand_in", &[("camera.bsn", SCENE)])?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "camera.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.draw_each_tip("run-tip", to, &|window| {
        let button = window.find_all("bar-run");
        button.first().map(|it| it.bounds().center())
    })?;
    scene.draw_usual("plus", to)?;
    pointer(&mut scene, |window, cx| {
        let plus = window.find_all("add-to-scene");
        if let Some(at) = plus.first().map(ElementSnapshot::bounds) {
            window.pointer_move(at.center(), None, cx);
        }
    })?;
    scene.settle()?;
    scene.draw_now("plus-tip", to)?;
    scene.click("view")?;
    scene.wait_for("small-picture")?;
    scene.draw("no-room", to)?;
    scene.run("scene::LookThroughCamera", None)?;
    scene.wait_for("my-view")?;
    scene.make_smallest_at_200()?;
    scene.draw_now("through-smallest-200", to)?;
    let tree = serde_json::json!({ "panel": "scene" });
    scene.run("panel::Toggle", Some(tree))?;
    scene.wait_for("add-to-scene")?;
    scene.draw_now("plus-smallest-200", to)?;
    drop(scene);
    new_game(to)
}

/// The bar at the bottom while a new game is built.
fn new_game(to: &Path) -> Made {
    let (desk, folder) = game("wrensmith_stand_in", &[])?;
    desk::write(&folder.join("build.rs"), WAITS)?;
    let mut scene = open(desk, &folder)?;
    scene.wait("the number of parts", &|window| {
        let line = window.try_find("project-state");
        line.is_some_and(|it| it.label().is_some_and(|said| said.contains(" of ")))
    })?;
    scene.make_at_200(1440., 900.)?;
    scene.draw_now("new-game-200", to)?;
    scene.make_smallest_at_200()?;
    scene.draw_now("new-game-smallest-200", to)
}
