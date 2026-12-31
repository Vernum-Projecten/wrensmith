// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app on Windows that installs a real package over itself. `packaging/windows/try.ps1` makes the packages
//! and looks at the result.

use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use serde_json::json;
use wrensmith_update::Next;

use crate::support::{Answer, App, World};

const NEXT: &str = "WRENSMITH_TEST_NEXT";
const WORLD: &str = "WRENSMITH_TEST_WORLD";

/// Updates the app and ends. The other test starts it, and otherwise it does nothing.
#[test]
fn an_app_that_installs() -> Answer {
    let (Some(next), Ok(world)) = (env::var_os(NEXT), env::var(WORLD)) else {
        return Ok(());
    };
    let again = next == "again";
    let next = if again { Next::StartAgain } else { Next::End };
    let start = App::described(&world)?.update(next)?;
    assert_eq!(start.is_some(), again);
    fs::write(
        "start.txt",
        start.unwrap_or_default().to_str().ok_or("no text")?,
    )?;
    Ok(())
}

/// The project in which the app runs has an `msiexec.exe` of its own, and nobody may start that.
#[test]
#[ignore = "it installs WRENSMITH_PACKAGE for this user"]
#[expect(
    clippy::disallowed_types,
    reason = "the test starts the app that it stands for"
)]
fn the_app_installs_a_real_package() -> Answer {
    let given = |name: &str| env::var_os(name).ok_or_else(|| format!("{name} is missing"));
    let next: OsString = given("WRENSMITH_NEXT")?;
    let mut world = World::empty()?;
    world.app = PathBuf::from(given("LOCALAPPDATA")?).join(r"Programs\Wrensmith\wrensmith.exe");
    world.offer(fs::read(given("WRENSMITH_PACKAGE")?)?, &json!({}))?;
    let project = world.path().join("project");
    fs::create_dir_all(&project)?;
    fs::copy(&world.app, project.join("msiexec.exe"))?;

    let output = std::process::Command::new(env::current_exe()?)
        .args(["--exact", "installing::an_app_that_installs", "--nocapture"])
        .env(NEXT, &next)
        .env(WORLD, world.description())
        .current_dir(&project)
        .output()?;
    assert!(output.status.success(), "{output:?}");
    let start = fs::read_to_string(project.join("start.txt"))?;
    if !start.is_empty() {
        // GPUI starts it in this way.
        let done = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                "Start-Process -FilePath $env:START",
            ])
            .env("START", &start)
            .current_dir(&project)
            .status()?;
        assert!(done.success());
    }
    let ended = wait_for_the_installer(world.folders().cache())?;
    println!("msiexec ended with {ended}");
    // The script starts the app after that.
    thread::sleep(Duration::from_secs(5));
    Ok(())
}

/// Waits for the end of the log, which `msiexec` writes in UTF-16, and returns the code in it.
fn wait_for_the_installer(cache: &Path) -> Result<String, Box<dyn Error>> {
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(150) {
        for entry in fs::read_dir(cache.join("update"))? {
            let path = entry?.path();
            if path.extension().is_some_and(|end| end == "log") {
                // `msiexec` can still have it open for itself.
                let mut log = fs::read(path).unwrap_or_default();
                log.retain(|byte| *byte != 0);
                let log = String::from_utf8_lossy(&log);
                if log.contains("Logging stopped") {
                    let code = log.rsplit_once("MainEngineThread is returning ");
                    let code = code.and_then(|(_, rest)| rest.split_whitespace().next());
                    return Ok(code.ok_or("no code")?.to_owned());
                }
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
    Err("the installer does not end".into())
}
