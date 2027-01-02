// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window that compares a scene with its file, after another program changed the file.

use std::fs;
use std::path::Path;

use gpui_kit::test::TestWindowExt;
use wrensmith_scene::{Edit, OpenScene, Place};

use super::projects::Made;
use super::scenes::{game, keep_edits, open, show, wait_for_the_picture};

const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// The island, with the places of these three things, and with what comes at the end.
fn island([kestrel, rock, sun]: [&str; 3], more: &str) -> String {
    let place = |at: &str| format!("{TRANSFORM} {{ translation: glam::Vec3 {{ {at} }} }}");
    format!(
        "#Sun\n{}\n--\nbevy_ecs::name::Name(\"Kestrel 41\")\n{}\n{rock}{more}",
        place(sun),
        place(kestrel)
    )
}

fn rock(number: u8) -> String {
    format!(
        "--\nbevy_ecs::name::Name(\"Rock {number}\")\n{TRANSFORM} {{ scale: glam::Vec3 {{ x: 1.0, y: 1.0, z: 1.0 }} }}\n"
    )
}

pub(crate) fn compare(to: &Path) -> Made {
    const KESTREL: &str = "x: 1.1, y: 2.31, z: -3.0";
    const SUN: &str = "x: 0.0, y: 8.0, z: 0.0";
    let rocks = [7, 12].map(rock).concat();
    let first = island([KESTREL, &rocks, SUN], "");
    let (desk, folder) = game("wrensmith_stand_in", &[("island.bsn", &first)])?;
    let scene = OpenScene::from_file(&first)?;
    let [_, kestrel, _, rock_12] = scene.document().all_things()[..] else {
        return Err("four things".into());
    };
    let set = |thing, field: &str, value: &str| -> Result<Edit, Box<dyn std::error::Error>> {
        Ok(Edit::SetValue {
            things: vec![thing],
            part: TRANSFORM.to_owned(),
            field: field.parse()?,
            value: value.to_owned(),
        })
    };
    let trees = "bevy_ecs::name::Name(\"Oak 1\")\n--\nbevy_ecs::name::Name(\"Oak 2\")\n--\nbevy_ecs::name::Name(\"Oak 3\")\n";
    let edits = vec![
        set(
            kestrel,
            "translation",
            "glam::Vec3 { x: 1.1, y: 2.31, z: 5.4 }",
        )?,
        set(rock_12, "scale", "glam::Vec3 { x: 1.5, y: 1.5, z: 1.5 }")?,
        Edit::Add {
            place: Place::After(rock_12),
            things: trees.to_owned(),
        },
    ];
    keep_edits(&desk, &folder, "island.bsn", &first, edits)?;
    let mut scene = open(desk, &folder)?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;

    let file = folder.join("assets/island.bsn");
    let sun = "x: 0.0, y: 12.0, z: 0.0";
    fs::write(&file, island([KESTREL, &rock(12), sun], ""))?;
    scene.wait_for("file-changed")?;
    scene.wait("the comparison", &|window| {
        let keep = window.try_find("keep-both-in-line");
        keep.is_some_and(|it| it.disabled() != Some(true))
    })?;
    scene.draw("compare-line", to)?;
    scene.click("compare-file")?;
    scene.wait_for("compare")?;
    scene.draw("compare", to)?;
    scene.click("cancel")?;

    let moved = "x: 4.2, y: 2.05, z: 5.4";
    fs::write(&file, island([moved, &rock(7), sun], ""))?;
    scene.wait_for("compare-file")?;
    scene.click("compare-file")?;

    scene.wait("the choices", &|window| {
        window.try_find(("clash", 1_usize)).is_some()
    })?;
    scene.draw("compare-choose", to)?;
    scene.click("file")?;
    scene.settle()?;
    scene.draw("compare-chosen", to)
}
