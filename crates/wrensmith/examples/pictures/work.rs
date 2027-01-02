// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The list of background work, with real builds and a version that nobody made.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::MouseButton;
use gpui_kit::test::{TestEventExt, TestWindowExt};
use wrensmith_update::{Problem, Step};

use crate::desk::write;
use crate::frame::report;
use crate::projects::{Made, Scene, new_desk};
use crate::stand_in::{StandIn, failed, loading, offered, preparing};

const GOOD: &str = "fn main() { bevy::run() }\n";
const WRONG: &str = "fn main() { bevy::walk(); bevy::jump() }\n";

/// A build script that waits while the file `go` is not there.
const GATE: &str = "fn main() {\n    println!(\"cargo::rerun-if-changed=go\");\n    \
                    for _ in 0..600 {\n        if std::path::Path::new(\"go\").exists() { return; }\n        \
                    std::thread::sleep(std::time::Duration::from_millis(100));\n    }\n}\n";

pub(crate) fn draw_all(to: &Path) -> Made {
    let mut desk = new_desk()?;
    let evolution = desk.game("evolution", GOOD)?;
    let asteroids = desk.game("asteroids", GOOD)?;
    for folder in [&evolution, &asteroids] {
        write(&folder.join("build.rs"), GATE)?;
    }
    write(&evolution.join("go"), "")?;
    let updater = Arc::new(StandIn::new(offered()));
    desk.updater = Some(updater.updater());
    let mut scene = Scene::open(desk)?;
    scene.wait_for("home")?;
    scene.click("work")?;
    scene.draw("work-empty", to)?;
    scene.click("close-work")?;

    scene.open_folder(&evolution)?;
    scene.click("trust")?;
    scene.wait_for("run-game")?;
    updater.becomes(&loading(1_000_000, None));
    scene.settle()?;
    updater.becomes(&failed(Step::Download, Problem::NoAnswer("no".into())));
    write(&evolution.join("src/main.rs"), WRONG)?;
    scene.click("build-again")?;
    scene.wait_for("show-problems")?;
    scene.draw("work-failed", to)?;

    write(&evolution.join("src/main.rs"), GOOD)?;
    fs::remove_file(evolution.join("go"))?;
    scene.click("build-again")?;
    scene.click("stop")?;
    scene.click("build-again")?;
    scene.wait("the first part", &|window| window.try_find("now").is_some())?;
    updater.becomes(&preparing());
    scene.settle()?;
    scene.click("work")?;
    scene.draw("work-states", to)?;
    scene.draw_strong("work-states", to)?;
    drop(scene);
    crate::scenes::slow(to)
}

/// A build script that keeps every part of the processor busy for a while.
const BUSY: &str = "fn main() {\n    let until = std::time::Instant::now() + std::time::Duration::from_secs(25);\n    \
                    let parts = std::thread::available_parallelism().unwrap().get();\n    \
                    let work = || while std::time::Instant::now() < until { std::hint::spin_loop() };\n    \
                    std::thread::scope(|scope| for _ in 0..parts { scope.spawn(work); });\n}\n";

/// The most that a click may take (Q-10).
const MOST: Duration = Duration::from_millis(100);

/// Times a click on the button of the list until the window is drawn, while a build needs the whole computer and the
/// list is as long as it can be. Run it with `--release`.
///
/// The run at night holds it to the 100 milliseconds of Q-10. Its computers are shared, so one click can wait for somebody
/// else, and the one in the middle counts.
pub(crate) fn measure() -> Made {
    let mut desk = new_desk()?;
    let game = desk.game("evolution", GOOD)?;
    write(&game.join("build.rs"), BUSY)?;
    let updater = Arc::new(StandIn::new(offered()));
    desk.updater = Some(updater.updater());
    let mut scene = Scene::open(desk)?;
    scene.wait_for("home")?;
    for _ in 0..100 {
        updater.becomes(&loading(1_000_000, None));
        scene.cx.run_until_parked();
        updater.becomes(&failed(Step::Download, Problem::NoAnswer("no".into())));
        scene.cx.run_until_parked();
    }
    scene.open_folder(&game)?;
    scene.click("trust")?;
    scene.wait("the first part", &|window| window.try_find("now").is_some())?;
    let window = scene.window().ok_or("no window")?;
    let (mut opens, mut closes) = (Vec::new(), Vec::new());
    for _ in 0..100 {
        for times in [&mut opens, &mut closes] {
            let button = scene
                .cx
                .update_window(window, |_, window, _| window.find("work").bounds().center())?;
            let started = Instant::now();
            scene.cx.update_window(window, |_, window, cx| {
                window.pointer_down(button, MouseButton::Left, cx);
                window.pointer_up(button, MouseButton::Left, cx);
            })?;
            scene.cx.run_until_parked();
            scene
                .cx
                .update_window(window, |_, window, cx| window.render_frame(cx))?;
            times.push(started.elapsed());
        }
    }
    let still_builds = scene
        .cx
        .update_window(window, |_, window, _| window.try_find("now").is_some())?;
    if !still_builds {
        return Err("the build ended before the last click".into());
    }
    let middle = |times: &[Duration]| {
        let mut times = times.to_vec();
        times.sort_unstable();
        times.get(times.len() >> 1).copied()
    };
    let slow = [&opens, &closes]
        .into_iter()
        .any(|times| middle(times).is_none_or(|it| it > MOST));
    report("the list opens", opens);
    report("the list closes", closes);
    if slow {
        return Err("a click during a build takes longer than 100 milliseconds".into());
    }
    Ok(())
}
