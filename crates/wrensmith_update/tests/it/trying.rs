// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A new version starts once before it takes the place of the old one, and a start without a window counts.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

use wrensmith_update::Starts;
#[cfg(unix)]
use {
    crate::support::{App, World, failed, setup_with},
    serde_json::json,
    std::time::{Duration, Instant},
    wrensmith_update::{Problem, State, Step, Trial},
};

use crate::support::{Answer, NEW, OLD};

const HELPER: &str = env!("CARGO_BIN_EXE_wrensmith_update_helper");

/// Makes a folder with the app and its engine.
fn installed(folder: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let place = folder.join("new version");
    fs::create_dir_all(&place)?;
    for name in ["wrensmith", "wrensmith_engine"] {
        fs::copy(
            HELPER,
            place.join(name).with_extension(env::consts::EXE_EXTENSION),
        )?;
    }
    Ok(place)
}

#[expect(
    clippy::disallowed_types,
    reason = "the test itself is the old version"
)]
fn ask(place: &Path, temporary: &Path, engine: Option<&str>) -> Result<Output, Box<dyn Error>> {
    let app = place
        .join("wrensmith")
        .with_extension(env::consts::EXE_EXTENSION);
    let mut command = Command::new(app);
    command.arg("--self-check").current_dir(place);
    for name in ["TMPDIR", "TEMP", "TMP"] {
        command.env(name, temporary);
    }
    if let Some(engine) = engine {
        command.env("WRENSMITH_TEST_ENGINE", engine);
    }
    Ok(command.output()?)
}

#[test]
fn the_app_answers_with_its_engine_and_leaves_nothing_behind() -> Answer {
    let folder = tempfile::tempdir()?;
    let place = installed(folder.path())?;
    let temporary = folder.path().join("temporary");
    fs::create_dir_all(&temporary)?;

    let answer = ask(&place, &temporary, None)?;
    assert_eq!(
        String::from_utf8_lossy(&answer.stdout).trim(),
        "wrensmith 0.2.0 is ready",
        "{answer:?}"
    );
    assert!(answer.status.success());
    assert_eq!(fs::read_dir(&temporary)?.count(), 0);
    assert_eq!(fs::read_dir(&place)?.count(), 2);

    let other = ask(&place, &temporary, Some("0.1.0"))?;
    assert!(
        !other.status.success() && other.stdout.is_empty(),
        "{other:?}"
    );
    let engine = place
        .join("wrensmith_engine")
        .with_extension(env::consts::EXE_EXTENSION);
    fs::remove_file(engine)?;
    let alone = ask(&place, &temporary, None)?;
    assert!(
        !alone.status.success() && alone.stdout.is_empty(),
        "{alone:?}"
    );
    Ok(())
}

/// Where the old app and all that it starts write their files for the moment.
#[cfg(unix)]
fn temporary(world: &World) -> std::io::Result<PathBuf> {
    let folder = world.path().join("temporary");
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Updates to a version that does this when it is tried.
#[cfg(unix)]
fn update_to(world: &World, wish: &str, limit: Duration) -> Result<State, Box<dyn Error>> {
    let own = [
        ("WRENSMITH_TEST_WISH".into(), wish.into()),
        ("TMPDIR".into(), temporary(world)?.into()),
    ];
    update_in(world, env::vars_os().chain(own).collect(), limit)
}

#[cfg(unix)]
fn update_in(
    world: &World,
    environment: wrensmith_process::Environment,
    limit: Duration,
) -> Result<State, Box<dyn Error>> {
    let mut setup = setup_with(
        environment,
        OLD,
        world.source(),
        world.folders(),
        world.app.clone(),
    )?;
    setup.trial = Trial::Within(limit);
    App::open(setup).fetch()
}

#[cfg(unix)]
pub(crate) fn world() -> Result<World, Box<dyn Error>> {
    let world = World::empty()?;
    // On Linux the package is the program itself.
    let package = if cfg!(target_os = "macos") {
        crate::package::package(world.path(), "0.2.0")?
    } else {
        fs::read(HELPER)?
    };
    world.offer(package, &json!({}))?;
    Ok(world)
}

/// On Windows `packaging/windows/try.ps1` does this with real packages.
#[cfg(unix)]
#[test]
fn a_version_that_does_not_start_never_takes_the_place() -> Answer {
    let world = world()?;
    for (wish, limit) in [
        ("crash", Duration::from_mins(1)),
        ("ready 0.3.0", Duration::from_mins(1)),
        ("ready", Duration::from_mins(1)),
        ("hang", Duration::from_secs(2)),
    ] {
        let begin = Instant::now();
        let (step, problem) = failed(update_to(&world, wish, limit)?)?;
        assert_eq!(step, Step::Prepare, "{wish}");
        assert!(
            matches!(&*problem, Problem::DoesNotStart(_)),
            "{wish}: {}",
            problem.whole()
        );
        if wish == "hang" {
            // Far from the time that it would take, and with room for a slow computer.
            assert!(begin.elapsed() < Duration::from_secs(30), "{wish}");
        }
        assert_eq!(world.installed()?, "0.1.0", "{wish}");
        assert_eq!(world.beside()?, Vec::<String>::new(), "{wish}");
        assert_eq!(fs::read_dir(temporary(&world)?)?.count(), 0, "{wish}");
    }
    let state = update_to(&world, "ready 0.2.0", Duration::from_mins(1))?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    Ok(())
}

#[test]
fn the_third_start_after_two_without_a_window_needs_help() -> Answer {
    let folder = tempfile::tempdir()?;
    let begin = |version| Starts::begin(folder.path(), version);
    assert!(!begin(NEW).need_help());
    assert!(!begin(NEW).need_help());
    let third = begin(NEW);
    assert!(third.need_help());
    assert!(begin(NEW).need_help());
    third.opened();
    assert!(!begin(NEW).need_help());
    // Another version begins again.
    assert!(!begin(NEW).need_help());
    assert!(!begin(OLD).need_help());
    fs::write(folder.path().join("starts.json"), "{")?;
    assert!(!begin(NEW).need_help());
    Ok(())
}

/// Presses a key as a person does, in the window in front.
#[cfg(any(windows, target_os = "macos"))]
#[expect(clippy::disallowed_types, reason = "the test itself is the person")]
fn press(yes: bool) -> Answer {
    let output = if cfg!(windows) {
        let key = if yes { "%y" } else { "%n" };
        let script = format!(
            "$keys = New-Object -ComObject WScript.Shell; \
             if (-not $keys.AppActivate('Wrensmith')) {{ exit 1 }}; $keys.SendKeys('{key}')"
        );
        Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", &script])
            .output()?
    } else {
        // Return and Escape.
        let key = if yes { 36 } else { 53 };
        let script = format!("tell application \"System Events\" to key code {key}");
        Command::new("osascript").args(["-e", &script]).output()?
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("no window took the key: {output:?}").into())
    }
}

/// The checks at night run it, because it takes the keyboard for some seconds.
#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "it shows a window and presses its keys"]
#[expect(clippy::disallowed_types, reason = "the test itself starts the app")]
fn the_message_shows_and_hears_both_answers() -> Answer {
    for (yes, wanted) in [(false, "false Start"), (true, "false End")] {
        let folder = tempfile::tempdir()?;
        let mut app = Command::new(HELPER)
            .env(
                "WRENSMITH_TEST_WISH",
                format!("help {}", folder.path().display()),
            )
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        // The first dialog of a day takes some seconds.
        std::thread::sleep(std::time::Duration::from_secs(8));
        if let Err(error) = press(yes) {
            app.kill()?;
            return Err(error);
        }
        let answer = app.wait_with_output()?;
        assert_eq!(
            String::from_utf8_lossy(&answer.stdout).trim(),
            wanted,
            "{answer:?}"
        );
    }
    Ok(())
}

/// A desktop whose tools are small scripts, which write down what they are asked.
#[cfg(target_os = "linux")]
struct Desktop {
    folder: tempfile::TempDir,
}

#[cfg(target_os = "linux")]
impl Desktop {
    /// Has these tools, which end with these codes.
    fn new(tools: &[(&str, &str)]) -> Result<Self, Box<dyn Error>> {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir()?;
        let desktop = Self { folder };
        let place = desktop.folder.path().join("tools");
        fs::create_dir_all(&place)?;
        // The oldest system that a version needs is compared with what this one says.
        std::os::unix::fs::symlink("/usr/bin/getconf", place.join("getconf"))?;
        for (name, code) in tools {
            let file = place.join(name);
            let script = format!(
                "#!/bin/sh\necho \"{name} $*\" >> '{}'\nexit {code}\n",
                desktop.folder.path().join("asked").display()
            );
            fs::write(&file, script)?;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
        }
        Ok(desktop)
    }

    /// Starts the app as version 0.2.0. Returns whether it needed help and what it does then, and what the
    /// tools were asked.
    #[expect(clippy::disallowed_types, reason = "the test itself starts the app")]
    fn start(&self, source: Option<&str>) -> Result<(String, String), Box<dyn Error>> {
        let asked = self.folder.path().join("asked");
        fs::write(&asked, "")?;
        let mut app = Command::new(HELPER);
        app.env(
            "WRENSMITH_TEST_WISH",
            format!("help {}", self.folder.path().display()),
        )
        .env("PATH", self.folder.path().join("tools"));
        if let Some(source) = source {
            app.env("WRENSMITH_TEST_SOURCE", source);
        }
        let answer = app.output()?;
        let said = String::from_utf8_lossy(&answer.stdout).trim().to_owned();
        if said.is_empty() {
            return Err(format!("{answer:?}").into());
        }
        Ok((said, fs::read_to_string(asked)?))
    }

    fn count_two(&self) {
        for _ in 0..2 {
            let _counted = Starts::begin(self.folder.path(), NEW);
        }
    }
}

/// How `zenity` says no when it has a window. Without a screen it ends with 1.
#[cfg(target_os = "linux")]
const ZENITY_NO: &str = "\"$ZENITY_CANCEL\"";

#[cfg(target_os = "linux")]
#[test]
fn linux_asks_with_the_tool_of_the_desktop() -> Answer {
    for (tool, code, busctl, wanted, opens) in [
        ("zenity", "0", "0", "End", true),
        ("zenity", ZENITY_NO, "0", "Start", false),
        ("kdialog", "0", "0", "End", true),
        ("kdialog", "1", "0", "Start", false),
        // Nobody can be asked: no screen, a crash, and no tool.
        ("zenity", "1", "0", "Start", true),
        ("kdialog", "134", "0", "Start", true),
        ("none", "0", "0", "Start", true),
        // The page does not open.
        ("zenity", "0", "1", "Start", true),
        ("none", "0", "1", "Start", true),
    ] {
        let desktop = Desktop::new(&[(tool, code), ("busctl", busctl)])?;
        desktop.count_two();
        let (said, asked) = desktop.start(None)?;
        let case = format!("{tool} {code} {busctl}: {asked}");
        assert_eq!(said, format!("true {wanted}"), "{case}");
        assert_eq!(asked.contains("showed no window"), tool != "none", "{case}");
        assert_eq!(asked.contains("OpenURI"), opens, "{case}");
        if opens {
            assert!(asked.contains("/releases/tag/v0.2.0"), "{case}");
        }
    }
    Ok(())
}

/// The help never keeps somebody out of an app that works again.
#[cfg(target_os = "linux")]
#[test]
fn nobody_is_locked_out() -> Answer {
    let without = Desktop::new(&[("busctl", "0")])?;
    without.count_two();
    for _ in 0..3 {
        assert_eq!(without.start(None)?.0, "true Start");
    }
    let with = Desktop::new(&[("zenity", "0"), ("busctl", "0")])?;
    with.count_two();
    assert_eq!(with.start(None)?.0, "true End");
    // The person installed it again.
    assert!(!Starts::begin(with.folder.path(), NEW).need_help());
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn the_message_names_only_a_newer_version_that_can_start_here() -> Answer {
    for (offered, oldest, named) in [
        ("0.3.0", None, "0.3.0"),
        ("0.3.0", Some("2.1"), "0.3.0"),
        ("0.3.0", Some("99.0"), "0.2.0"),
        ("0.2.0", None, "0.2.0"),
        ("0.1.9", None, "0.2.0"),
    ] {
        let world = World::empty()?;
        let asset = json!({
            "name": "Wrensmith", "url": "http://127.0.0.1/package", "os": env::consts::OS,
            "arch": env::consts::ARCH, "format": crate::package::FORMAT, "size": 7,
            "sha256": crate::support::hex(b"package"),
            "signature": world.packages.sign(b"package", "a package")?, "minimum_os_version": oldest,
        });
        world.publish(&asset, &json!({ "version": offered }))?;
        let source = world.source();
        let given = [source.versions.key, source.packages.key, source.address].join(" ");
        let desktop = Desktop::new(&[("zenity", "0"), ("busctl", "0")])?;
        desktop.count_two();
        let (_, asked) = desktop.start(Some(&given))?;
        let case = format!("{offered} {oldest:?}: {asked}");
        assert_eq!(asked.contains("0.3.0 is newer"), named == "0.3.0", "{case}");
        assert_eq!(
            asked.matches(&format!("/releases/tag/v{named}")).count(),
            2,
            "{case}"
        );
    }
    Ok(())
}

/// Makes an `AppImage` as `packaging/linux/package.sh` does, with a small program in it.
#[cfg(target_os = "linux")]
#[expect(clippy::disallowed_types, reason = "the test itself makes a package")]
pub(crate) fn appimage(folder: &Path, program: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt as _;
    const START: &str = include_str!("../../../../packaging/linux/AppRun");
    let given = |name: &str| env::var_os(name).ok_or_else(|| format!("{name} is missing"));
    let app = folder.join("Wrensmith.AppDir");
    let programs = app.join("usr/bin");
    fs::create_dir_all(&programs)?;
    fs::copy(program, programs.join("wrensmith"))?;
    fs::copy(HELPER, programs.join("wrensmith_engine"))?;
    fs::write(app.join("AppRun"), START.replace("@GLIBC@", "2.39"))?;
    fs::set_permissions(app.join("AppRun"), fs::Permissions::from_mode(0o755))?;
    fs::write(
        app.join("wrensmith.desktop"),
        "[Desktop Entry]\nType=Application\nName=Wrensmith\nExec=wrensmith\nIcon=wrensmith\nCategories=Development;\n",
    )?;
    fs::write(app.join("wrensmith.svg"), "<svg/>")?;
    let result = folder.join("made");
    let made = Command::new(given("APPIMAGETOOL")?)
        .args([
            "--appimage-extract-and-run",
            "--no-appstream",
            "--runtime-file",
        ])
        .arg(given("APPIMAGE_RUNTIME")?)
        .args([&app, &result])
        .env("ARCH", "x86_64")
        .output()?;
    if !made.status.success() {
        return Err(format!("{made:?}").into());
    }
    Ok(fs::read(result)?)
}

/// It mounts itself while it runs, and a system does not allow that in every folder.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "it needs the tools of packaging/linux/tools.sh, and folders in WRENSMITH_PLACES"]
fn a_real_appimage_is_tried_wherever_the_app_lies() -> Answer {
    let places = env::var_os("WRENSMITH_PLACES").ok_or("WRENSMITH_PLACES is missing")?;
    let mounts = || -> std::io::Result<usize> {
        let mounts = fs::read_to_string("/proc/mounts")?;
        Ok(mounts.matches("/.mount_").count())
    };
    let before = mounts()?;
    for place in env::split_paths(&places) {
        for (wish, limit) in [("", 60), ("hang", 5)] {
            // Of its own, because the first version is ready again after the next start.
            let world = World::empty_in(&place)?;
            world.offer(appimage(world.path(), HELPER)?, &json!({}))?;
            let own = [("WRENSMITH_TEST_WISH".into(), wish.into())];
            let environment = env::vars_os().chain(own).collect();
            let state = update_in(&world, environment, Duration::from_secs(limit))?;
            let case = format!("{} {wish:?}: {state:?}", place.display());
            if wish.is_empty() {
                assert!(matches!(state, State::Ready(_)), "{case}");
            } else {
                let (_, problem) = failed(state)?;
                assert!(matches!(&*problem, Problem::DoesNotStart(_)), "{case}");
            }
            // The mount goes away a moment after the program.
            let begin = Instant::now();
            while mounts()? > before && begin.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(100));
            }
            assert_eq!(mounts()?, before, "{case}");
            assert_eq!(world.beside()?, Vec::<String>::new(), "{case}");
        }
    }
    Ok(())
}
