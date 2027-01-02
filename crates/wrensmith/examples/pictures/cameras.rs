// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pictures of the cameras of a scene: the one that the game starts with, and what is wrong with them.

use std::fs;
use std::path::Path;

use gpui_kit::MouseButton;
use gpui_kit::test::TestWindowExt;

use super::projects::Made;
use super::sample;
use super::scenes::{choose, game, open, pointer, show, wait_for_the_picture};

const SCENE: &str = "#Cube bevy_world_serialization::components::WorldAssetRoot(\"models/cube.gltf#Scene0\")
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 0.6, y: 1.0, z: 0.0 } }
--
#Sun bevy_light::directional_light::DirectionalLight
bevy_transform::components::transform::Transform { rotation: glam::Quat { x: -0.5, y: 0.0, z: 0.0, w: 0.866 } }
--
bevy_ecs::name::Name(\"Game camera\") bevy_camera::components::Camera3d
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 0.0, y: 2.0, z: 6.0 } }
--
bevy_ecs::name::Name(\"Map camera\") bevy_camera::components::Camera3d bevy_camera::camera::Camera { CAMERA }
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 0.6, y: 6.0, z: 0.0 }, rotation: glam::Quat { x: -0.70710677, y: 0.0, z: 0.0, w: 0.70710677 } }
";

pub(crate) fn draw_all(to: &Path) -> Made {
    let with = |camera: &str| SCENE.replace("CAMERA", camera);
    let off = with("is_active: false").replace(
        "#Cube",
        "#Old bevy_camera::components::Camera3d bevy_camera::camera::Camera { is_active: false }\n--\n#Cube",
    );
    let off = off.replace(
        "bevy_ecs::name::Name(\"Game camera\") bevy_camera::components::Camera3d",
        "#Gone",
    );
    let texts = [
        ("island.bsn", with("order: 1")),
        ("over.bsn", with("order: 0")),
        ("off.bsn", off),
    ];
    let texts = texts.each_ref().map(|(name, text)| (*name, text.as_str()));
    let (desk, folder) = game("wrensmith_engine", &texts)?;
    fs::create_dir_all(folder.join("assets/models"))?;
    sample::write_cube(&folder.join("assets"), [0.3, 0.6, 0.2])?;
    let mut scene = open(desk, &folder)?;
    for (name, file) in [("over.bsn", "cameras-over"), ("off.bsn", "cameras-off")] {
        show(&mut scene, name)?;
        wait_for_the_picture(&mut scene)?;
        scene.wait_for("about-cameras")?;
        scene.has_view = true;
        scene.draw(file, to)?;
    }
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    scene.wait_for("first-camera")?;
    choose(&mut scene, "Game camera", MouseButton::Left)?;
    scene.wait_for("small-picture")?;
    scene.settle()?;
    scene.draw("camera-sees", to)?;
    choose(&mut scene, "Map camera", MouseButton::Left)?;
    scene.settle()?;
    scene.draw("camera-first", to)?;
    choose(&mut scene, "Map camera", MouseButton::Right)?;
    scene.draw_usual("camera-menu", to)?;
    pointer(&mut scene, |window, cx| window.press("escape", cx))?;
    // Two things can be lined up, and it is the eighth entry.
    choose(&mut scene, "Cube", MouseButton::Left)?;
    pointer(&mut scene, |window, cx| window.press("shift-down", cx))?;
    scene.settle()?;
    pointer(&mut scene, |window, cx| window.press("shift-f10", cx))?;
    for _ in 0..8 {
        pointer(&mut scene, |window, cx| window.press("down", cx))?;
    }
    pointer(&mut scene, |window, cx| window.press("right", cx))?;
    scene.draw_usual("line-up-menu", to)?;
    // The first one closes the inner menu.
    pointer(&mut scene, |window, cx| window.press("escape", cx))?;
    pointer(&mut scene, |window, cx| window.press("escape", cx))?;
    choose(&mut scene, "Map camera", MouseButton::Left)?;
    scene.settle()?;
    scene.run("scene::PutCameraWhereILook", None)?;
    scene.settle()?;
    scene.draw("camera-where-i-look", to)?;
    choose(&mut scene, "Game camera", MouseButton::Left)?;
    scene.run("scene::LookThroughCamera", None)?;
    scene.wait_for("through")?;
    scene.settle()?;
    scene.draw("camera-through", to)?;
    scene.run("scene::LockOrUnlock", None)?;
    scene.settle()?;
    scene.draw("camera-through-locked", to)
}
