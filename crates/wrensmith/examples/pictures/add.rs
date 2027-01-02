// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add something" in each of its states.

use std::error::Error;
use std::fs;
use std::path::Path;

use gpui_kit::test::{TestEventExt, TestWindowExt};
use gpui_kit::{MouseButton, point};
use serde_json::{Map, Value, json};

use crate::frame::type_keys;
use crate::messages::Made;
use crate::projects::Scene;
use crate::sample;
use crate::scenes::{HUT, game, open, pointer, show, wait_for_the_picture};

/// A box of a model: its colour, its middle and its size.
type Part = ([f32; 3], [f32; 3], [f32; 3]);

const LEAF: [f32; 3] = [0.1, 0.35, 0.12];
const BARK: [f32; 3] = [0.3, 0.17, 0.08];
const FUR: [f32; 3] = [0.75, 0.3, 0.1];
const STONE: [f32; 3] = [0.4, 0.4, 0.42];

/// Models of a project, one with a name that is too long for its place, and one that is broken.
const MODELS: [(&str, &[Part]); 6] = [
    (
        "creatures/fast_creature",
        &[
            (FUR, [0.0, 0.7, 0.0], [0.5, 0.5, 1.4]),
            (FUR, [0.0, 1.1, 0.8], [0.4, 0.4, 0.5]),
            (FUR, [0.0, 0.25, 0.5], [0.4, 0.5, 0.15]),
            (FUR, [0.0, 0.25, -0.5], [0.4, 0.5, 0.15]),
        ],
    ),
    (
        "creatures/slow_creature",
        &[
            (LEAF, [0.0, 0.5, 0.0], [1.4, 0.7, 1.6]),
            (FUR, [0.0, 0.3, 1.0], [0.4, 0.35, 0.5]),
        ],
    ),
    ("creatures/the_oldest_creature_of_the_island", &[]),
    (
        "plants/cactus",
        &[
            (LEAF, [0.0, 1.0, 0.0], [0.4, 2.0, 0.4]),
            (LEAF, [0.5, 1.0, 0.0], [0.7, 0.3, 0.3]),
            (LEAF, [0.7, 1.4, 0.0], [0.3, 0.7, 0.3]),
        ],
    ),
    (
        "plants/pine",
        &[
            (BARK, [0.0, 0.4, 0.0], [0.3, 0.8, 0.3]),
            (LEAF, [0.0, 1.0, 0.0], [1.5, 0.5, 1.5]),
            (LEAF, [0.0, 1.5, 0.0], [1.0, 0.5, 1.0]),
            (LEAF, [0.0, 2.0, 0.0], [0.5, 0.5, 0.5]),
        ],
    ),
    (
        "rocks/rock_large",
        &[
            (STONE, [0.0, 0.4, 0.0], [1.6, 0.8, 1.2]),
            (STONE, [0.2, 1.0, 0.0], [0.9, 0.6, 0.8]),
        ],
    ),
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
    wait_for_the_models(&mut scene)?;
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
    for (model, parts) in MODELS {
        let file = models.join("models").join(format!("{model}.gltf"));
        let beside = file.parent().ok_or("no folder")?;
        fs::create_dir_all(beside)?;
        fs::copy(models.join("models/cube.bin"), beside.join("cube.bin"))?;
        fs::write(&file, of_boxes(&models, parts)?)?;
    }
    Ok(())
}

/// Returns a model of boxes, which are the cube of the project in other places, sizes and colours.
fn of_boxes(models: &Path, parts: &[Part]) -> Result<String, Box<dyn Error>> {
    let cube = fs::read_to_string(models.join("models/cube.gltf"))?;
    let mut model: Map<String, Value> = serde_json::from_str(&cube)?;
    let (mut nodes, mut meshes, mut materials) = (Vec::new(), Vec::new(), Vec::new());
    for (at, ([red, green, blue], middle, size)) in parts.iter().enumerate() {
        nodes.push(json!({ "mesh": at, "translation": middle, "scale": size }));
        meshes.push(json!({ "primitives": [{
            "attributes": { "POSITION": 0, "NORMAL": 1 }, "indices": 2, "material": at
        }] }));
        materials.push(json!({ "pbrMetallicRoughness": {
            "baseColorFactor": [red, green, blue, 1.0], "metallicFactor": 0.0
        } }));
    }
    let all: Vec<usize> = (0..parts.len()).collect();
    model.insert("scenes".into(), json!([{ "nodes": all }]));
    model.insert("nodes".into(), nodes.into());
    model.insert("meshes".into(), meshes.into());
    model.insert("materials".into(), materials.into());
    Ok(serde_json::to_string(&model)?)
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
    wait_for_the_models(&mut scene)?;
    // This one is broken.
    type_keys(&mut scene.cx, window, "right right");
    scene.draw("add-button-from-the-project", to)
}

/// All but the broken one have a picture then.
fn wait_for_the_models(scene: &mut Scene) -> Made {
    scene.wait("the pictures of the models", &|window| {
        let drawn = (0..=MODELS.len()).filter(|at| window.try_find(("drawn", *at)).is_some());
        drawn.count() == MODELS.len()
    })
}
