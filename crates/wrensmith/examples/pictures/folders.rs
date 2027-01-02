// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app shows when the folder of a project, or its whole disk, goes or is another one.

use std::fs;
use std::path::Path;

use gpui_kit::test::TestWindowExt;

use super::projects::Made;
use super::scenes::{HUT, game, keep_work, open, show, wait_for_the_picture};

/// A project whose folder goes, and then another one in its place.
pub(crate) fn folders(to: &Path) -> Made {
    let (desk, folder) = game(
        "wrensmith_stand_in",
        &[("island.bsn", HUT), ("herd.bsn", HUT)],
    )?;
    let other = game("wrensmith_stand_in", &[])?;
    for file in ["island.bsn", "herd.bsn"] {
        keep_work(&desk, &folder, file)?;
    }
    let mut scene = open(desk, &folder)?;
    scene.wait_for("run-game")?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let usual = fs::metadata(&folder)?.permissions();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000))?;
        show(&mut scene, "herd.bsn")?;
        scene.wait_for("decide")?;
        scene.draw("folder-closed", to)?;
        fs::set_permissions(&folder, usual)?;
        wait_for_the_picture(&mut scene)?;
        show(&mut scene, "island.bsn")?;
        wait_for_the_picture(&mut scene)?;
    }
    fs::rename(&folder, folder.with_file_name("moved"))?;
    show(&mut scene, "herd.bsn")?;
    scene.wait_for("scene-card")?;
    scene.wait("the words", &|window| {
        window.try_find("project-state").is_some()
    })?;
    scene.draw("folder-away", to)?;
    scene.make_smallest_with_large_text()?;
    fs::rename(&other.1, &folder)?;
    scene.wait_for("look-at-folder")?;
    scene.draw_now("folder-replaced-opens-at-200", to)?;
    scene.draw("folder-replaced", to)?;
    let window = scene.window().ok_or("no window")?;
    scene
        .cx
        .update_window(window, |_, window, cx| window.press("escape", cx))?;
    scene.run("panel::Open", Some(serde_json::json!({ "tab": "game" })))?;
    scene.draw("folder-not-trusted", to)
}

/// A project on a stick that says too little about itself. Only macOS makes one without an administrator.
#[cfg(target_os = "macos")]
pub(crate) fn disks(to: &Path) -> Made {
    use super::desk;
    use super::projects::Scene;
    use wrensmith_test_disks::{Disk, Kind};

    let (desk, usual) = game("wrensmith_stand_in", &[])?;
    let stick = Disk::make(
        Kind::ExFat,
        40,
        &desk.path("stick.dmg"),
        &desk.path("stick"),
    )?;
    let folder = stick.at.join("evolution");
    for file in [
        "Cargo.toml",
        "src/main.rs",
        "bevy/Cargo.toml",
        "bevy/src/lib.rs",
    ] {
        desk::write(&folder.join(file), &fs::read_to_string(usual.join(file))?)?;
    }
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.wait_for("lasts")?;
    scene.draw("trust-until-the-disk-goes", to)?;
    scene.click("trust")?;
    scene.wait_for("run-game")?;
    stick.take_away()?;
    // The build looks at the folder first.
    scene.click("run-game")?;
    scene.wait_for("build-again")?;
    scene.draw("disk-away", to)?;
    stick.connect()?;
    scene.wait_for("look-at-folder")?;
    scene.draw("disk-was-away", to)?;
    scene.click("look-at-folder")?;
    scene.wait_for("because")?;
    scene.draw("disk-was-away-question", to)
}
