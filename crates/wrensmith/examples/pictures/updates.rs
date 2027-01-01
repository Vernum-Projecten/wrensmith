// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Everything about a new version of the app, with a version that nobody made.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use gpui_kit::MouseButton;
use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use wrensmith::CheckForUpdates;
use wrensmith_update::{Keeper, Offer, Problem, State, Step, Version};

use crate::messages::Made;
use crate::projects::{Scene, new_desk};
use crate::stand_in::{StandIn, failed, loading, offer, offered, preparing, ready};

pub(crate) fn draw_all(to: &Path) -> Made {
    let checked = SystemTime::now();
    let not_ours = failed(Step::Prepare, Problem::NotTrusted("other".into()));
    let no_start = failed(Step::Prepare, Problem::DoesNotStart("no".into()));
    let no_answer = failed(Step::Check, Problem::NoAnswer("no".into()));
    let theirs = Problem::NoFolder {
        folder: "/Users/ann/Library/Caches/eu.wrensmith.Wrensmith".into(),
        cause: "no".into(),
    };
    let long =
        r"C:\Users\alexandra.vandenberghe\AppData\Local\Wrensmith\eu.wrensmith.Wrensmith\cache";
    let outside = Problem::OutsideOfTheProfile(long.into());
    let another_disk = Problem::NotAFolder(long.into());
    let too_many = failed(Step::Check, Problem::TooManyQuestions);
    for (name, state, keeper) in [
        ("outside", failed(Step::Download, outside), Keeper::App),
        (
            "another-disk",
            failed(Step::Download, another_disk),
            Keeper::App,
        ),
        ("too-many-questions", too_many, Keeper::App),
        ("no-folder", failed(Step::Download, theirs), Keeper::App),
        ("checking", State::Checking { offer: None }, Keeper::App),
        ("newest", State::Newest { checked }, Keeper::App),
        ("new", offered(), Keeper::App),
        ("test", test_version(), Keeper::App),
        ("unmoved", offered(), Keeper::Unmoved),
        ("elsewhere", without_size(), Keeper::Elsewhere),
        ("deb", deb(), Keeper::DebPackage),
        (
            "downloading",
            loading(31_000_000, Some(48_200_000)),
            Keeper::App,
        ),
        ("preparing", preparing(), Keeper::App),
        ("on-quit", ready(), Keeper::App),
        ("not-from-us", not_ours, Keeper::App),
        ("does-not-start", no_start, Keeper::App),
        ("no-answer", no_answer, Keeper::App),
        (
            "other",
            failed(Step::PutInPlace, Problem::Other("no".into())),
            Keeper::App,
        ),
    ] {
        let mut updater = StandIn::new(state);
        updater.keeper = keeper;
        let mut scene = begin(updater)?;
        scene.cx.update(|cx| cx.dispatch_action(&CheckForUpdates));
        scene.wait_for("update-window")?;
        scene.draw(&format!("update-{name}"), to)?;
        if matches!(name, "new" | "on-quit") {
            scene.draw_strong(&format!("update-{name}"), to)?;
        }
    }
    running(to)?;
    playing(to)?;
    settings(to)
}

fn begin(updater: StandIn) -> Result<Scene, Box<dyn std::error::Error>> {
    let mut desk = new_desk()?;
    desk.updater = Some(Arc::new(updater).updater());
    let mut scene = Scene::open(desk)?;
    scene.wait_for("home")?;
    // It opens in the background.
    scene.settle()?;
    Ok(scene)
}

fn test_version() -> State {
    let mut offer = offer();
    offer.version = Version {
        pre: "rc.1".parse().unwrap_or_default(),
        ..offer.version
    };
    for (change, version) in offer.changes.iter_mut().zip([offer.version.clone()]) {
        change.version = version;
    }
    State::Offered(Arc::new(offer))
}

fn without_size() -> State {
    State::Offered(Arc::new(Offer {
        size: None,
        ..offer()
    }))
}

fn deb() -> State {
    State::Offered(Arc::new(Offer {
        deb: Some("https://example.com/wrensmith.deb".to_owned()),
        ..offer()
    }))
}

/// A build that goes on while a version is ready, with the button in the bar of the project.
fn running(to: &Path) -> Made {
    let mut desk = new_desk()?;
    let folder = desk.game("herd", "fn main() { bevy::run() }\n")?;
    crate::desk::write(&folder.join("build.rs"), crate::projects::WAITS)?;
    desk.updater = Some(Arc::new(StandIn::new(ready())).updater());
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.click("trust")?;
    scene.wait("the first part", &|window| window.try_find("now").is_some())?;
    scene.wait_for("update")?;
    scene.draw("update-button", to)?;
    scene.click("update")?;
    scene.wait_for("update-window")?;
    scene.draw("update-running", to)
}

/// A game that runs while a version is ready.
fn playing(to: &Path) -> Made {
    const PLAYS: &str = "fn main() { std::thread::sleep(std::time::Duration::from_secs(600)) }\n";
    let mut desk = new_desk()?;
    let folder = desk.game("herd", PLAYS)?;
    desk.updater = Some(Arc::new(StandIn::new(ready())).updater());
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.click("trust")?;
    scene.wait_for("run-game")?;
    scene.run("wrensmith::RunGame", None)?;
    scene.wait_for("bar-stop")?;
    scene.click("update")?;
    scene.wait_for("update-window")?;
    scene.draw("update-game-runs", to)
}

fn settings(to: &Path) -> Made {
    for (name, state) in [("newest", State::Unknown), ("new", offered())] {
        let mut updater = StandIn::new(state);
        updater.checked = Mutex::new(SystemTime::now().checked_sub(Duration::from_mins(5)));
        let mut scene = begin(updater)?;
        scene.run("wrensmith::EditorSettings", None)?;
        scene.wait_for("text-size")?;
        let window = scene.window().ok_or("no window")?;
        scene.cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let place = window.find_by_label("Updates").bounds().center();
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        })?;
        scene.wait_for("look-for-versions")?;
        scene.draw(&format!("settings-updates-{name}"), to)?;
    }
    Ok(())
}
