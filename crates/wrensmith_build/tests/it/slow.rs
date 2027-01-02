// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Builds every template with the real Bevy. This takes minutes and needs a network.
//!
//! Run them with `cargo nextest run -p wrensmith_build --run-ignored only`. They are for the
//! run at night. They share one folder for what Cargo builds, in `target/tmp/templates`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use wrensmith_build::{Build, GameEnd, Outcome, RunningGame};
use wrensmith_process::{Folder, Output, Program, Programs, Start, Word};
use wrensmith_project::create::{NewProject, ProjectName, Template, templates};
use wrensmith_project::loader::LoaderSource;
use wrensmith_project::look::look_at;
use wrensmith_project::trust::{OwnFolders, TrustFile, TrustQuestion, TrustedProject};
use wrensmith_project::{Build as AppBuild, Folders};

use crate::support::{Answer, App, listen, the_game};

/// The first build of Bevy, on a slow computer.
const HOUR: Duration = Duration::from_hours(1);

/// A game that does not work ends sooner than this.
const PLAYED: Duration = Duration::from_secs(15);

/// The game starts and shows a changed scene sooner than this, also on a slow computer.
const SHOWS: Duration = Duration::from_mins(5);

fn app() -> Result<App, Box<dyn std::error::Error>> {
    let mut app = App::new()?;
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("templates");
    app.set("CARGO_TARGET_DIR", target);
    // The crates that this computer has already do not have to be downloaded again.
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    let home = home.or_else(|| Some(std::env::home_dir()?.join(".cargo")));
    app.set("CARGO_HOME", home.ok_or("no home folder")?);
    for name in [
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "XAUTHORITY",
    ] {
        if let Some(value) = std::env::var_os(name) {
            app.set(name, value);
        }
    }
    Ok(app)
}

fn create(app: &App, template: &Template) -> Result<TrustedProject, Box<dyn std::error::Error>> {
    // The one in this folder, and not the last one that is released.
    let loader = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("wrensmith_loader");
    let created = NewProject {
        // Each sign here means something to Rust or to TOML.
        title: "Zoë's \"big\" game \\ 島 {}",
        name: ProjectName::new(template.id())?,
        parent: &app.path("games"),
        template,
        instructions_for_ai: true,
    }
    .create_with(&LoaderSource::Folder(loader))?;
    let file = TrustFile::new(&Folders::inside(&app.path("app"), AppBuild::Release));
    let look = look_at(created.root().folder())?;
    let question = TrustQuestion::about(&look, &OwnFolders::default());
    match file.trust_new(&created, &question) {
        Some(granted) => Ok(granted.project),
        None => Err(format!("{question:?}").into()),
    }
}

fn runs(programs: &Programs, start: Start) -> Result<(), String> {
    let start = start
        .output(Output::Keep { bytes: 100_000 })
        .errors(Output::Keep { bytes: 100_000 });
    let running = programs.start(start).map_err(|error| error.to_string())?;
    let ended = running.wait(HOUR);
    let words = running.errors().map(|kept| kept.take().text);
    match ended {
        Some(ended) if ended.went_well() => Ok(()),
        other => Err(format!("{other:?}: {}", words.unwrap_or_default())),
    }
}

#[test]
#[ignore = "slow, and it needs a network"]
fn every_template_passes_cargo_check_with_and_without_dev() -> Answer {
    let app = app()?;
    let programs = app.open()?;
    for template in templates()? {
        let project = create(&app, &template)?;
        for more in [&[][..], &["--features", "dev"][..]] {
            let start = Start::new(Program::named("cargo"), Folder::project(&project))
                .argument(Word::fixed("check"))
                .arguments(more.iter().copied().map(Word::fixed))
                // A warning in a new project would be ours.
                .set("CARGO_BUILD_WARNINGS", Word::fixed("deny"));
            runs(&programs, start).map_err(|error| format!("{}: {error}", template.id()))?;
        }
        check_crates(&template, project.root().folder())?;
    }
    Ok(())
}

/// The crates of Windows and the ones that draw hand values of the system to each other. With two
/// versions of one of them, a game does not build or has everything twice.
fn check_crates(template: &Template, project: &Path) -> Answer {
    let lock = std::fs::read_to_string(project.join("Cargo.lock"))?;
    let names = lock.lines().filter_map(|line| line.strip_prefix("name = "));
    let names: Vec<&str> = names.map(|name| name.trim_matches('"')).collect();
    for name in [
        "windows",
        "windows-core",
        "wgpu",
        "wgpu-hal",
        "bevy",
        "bevy_ecs",
    ] {
        let count = names.iter().filter(|found| **found == name).count();
        assert_eq!(count, 1, "{name} in the template {}", template.id());
    }
    let mut ours: Vec<&str> = names;
    ours.retain(|name| name.starts_with("wrensmith"));
    let expected = ["wrensmith_bsn", "wrensmith_loader"];
    assert_eq!(ours, expected, "in the template {}", template.id());
    Ok(())
}

#[test]
#[ignore = "slow, needs a network and a screen, and shows two windows for some seconds"]
fn every_template_builds_and_runs() -> Answer {
    let app = app()?;
    let programs = app.open()?;
    for template in templates()? {
        let project = create(&app, &template)?;
        let folder = project.root().folder();
        let begun = Instant::now();
        let build = Build::start(&programs, &project, &the_game(folder)?)?;
        let told = listen(&build, HOUR)?;
        if !matches!(told.outcome, Outcome::Succeeded { program: Some(_) }) {
            return Err(format!("{:?}: {}", told.outcome, build.details()).into());
        }
        assert_eq!(told.messages, [], "a new project has no warnings");
        report(&template, begun, told.progress.len());
        plays(&programs, &project)?;
    }
    Ok(())
}

#[expect(clippy::print_stderr, reason = "the run at night keeps the times")]
fn report(template: &Template, begun: Instant, steps: usize) {
    let seconds = begun.elapsed().as_secs();
    eprintln!("{}: {seconds} seconds, {steps} steps", template.id());
}

#[expect(clippy::print_stderr, reason = "the run at night keeps the times")]
fn report_change(file: &Path, begun: Instant) {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    eprintln!("{name} shows after {} seconds", begun.elapsed().as_secs());
}

/// Saves a scene, and then one inside it, until the running game shows each.
fn follows(game: &RunningGame, scenes: &Path) -> Answer {
    let (first, inner) = (scenes.join("first.bsn"), scenes.join("inner.bsn"));
    let text = std::fs::read_to_string(&first)?;
    std::fs::write(&inner, "#Inner\n")?;
    let with_inner = format!("{text}\n--\n:\"scenes/inner.bsn\"\n");
    for (file, text) in [(&first, with_inner.as_str()), (&inner, "#Inner\n")] {
        // The loader writes this into the log each time when the first scene shows something new.
        let count = || {
            let says = "first.bsn changed, and shows in 1 places";
            game.details().raw().matches(says).count()
        };
        let (before, begun) = (count(), Instant::now());
        let mut more = String::new();
        while count() == before {
            if let Some(end) = game.wait(Duration::ZERO) {
                return Err(format!("{end:?}: {}", game.details()).into());
            }
            assert!(begun.elapsed() < SHOWS, "{}", game.details());
            // Nobody knows when the game has read the scene for the first time.
            more.push('\n');
            std::fs::write(file, format!("{text}{more}"))?;
            std::thread::sleep(Duration::from_secs(3));
        }
        report_change(file, begun);
    }
    Ok(())
}

/// Starts the game as the app does, and sees that it shows a changed scene and goes on without a mistake.
fn plays(programs: &Arc<Programs>, project: &TrustedProject) -> Answer {
    let folder = project.root().folder();
    let game = RunningGame::start(programs, project, &the_game(folder)?)?;
    follows(&game, &folder.join("assets/scenes"))?;
    let ended = game.wait(PLAYED);
    let words = game.details().raw().clone();
    if let Some(end) = ended {
        return Err(format!("{end:?}: {words}").into());
    }
    // `wgpu` looks for Vulkan first. Without a driver for it that is an error in the log, and the
    // game uses another way to draw.
    let is_bad = |line: &str| {
        line.contains("panicked")
            || line.contains("ERROR") && !line.contains("wgpu_hal::vulkan::instance")
    };
    assert!(!words.lines().any(is_bad), "{words}");
    game.stop();
    let ended = game.wait(PLAYED);
    assert!(matches!(ended, Some(GameEnd::Stopped)), "{ended:?}");
    Ok(())
}

/// Cargo builds `dev` with Bevy as a library beside the game, and only a start shows that the game finds it.
///
/// A feature of Bevy for tests saves a picture of the window after 600 frames, and ends the game well:
/// <https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_dev_tools/src/ci_testing/mod.rs>
#[test]
#[ignore = "slow, needs a network and a screen, and shows two windows for some seconds"]
fn every_template_starts_with_dev_and_ends_well() -> Answer {
    let app = app()?;
    let programs = app.open()?;
    app.write("plan.ron", "(events: [(600, ScreenshotAndExit)])")?;
    for template in templates()? {
        let project = create(&app, &template)?;
        let start = Start::new(Program::named("cargo"), Folder::project(&project))
            .arguments(["run", "--features", "dev,bevy/bevy_ci_testing"].map(Word::fixed))
            .set("CI_TESTING_CONFIG", Word::path(&app.path("plan.ron"))?);
        runs(&programs, start).map_err(|error| format!("{}: {error}", template.id()))?;
        let picture = image::open(project.root().folder().join("screenshot-600.png"))?.into_rgb8();
        let middle = picture.get_pixel(
            picture.width().div_euclid(2),
            picture.height().div_euclid(2),
        );
        // macOS lets nobody draw into a window that is covered, and behind a locked screen all of them are. Bevy's
        // own background is grey, so a black picture is one that nobody drew.
        if cfg!(target_os = "macos") && middle.0 == [0; 3] {
            continue;
        }
        // Each first scene has something in the middle, and nothing in the corner.
        assert_ne!(middle, picture.get_pixel(0, 0), "{}", template.id());
    }
    Ok(())
}
