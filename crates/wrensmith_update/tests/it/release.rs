// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An older app that takes the files of a real release, before anybody else sees them.
//! `.github/workflows/release.yml` starts it.

use std::path::{Path, PathBuf};
use std::{env, fs};

use serde_json::Value;
use wrensmith_project::{Build, Folders};
use wrensmith_update::{Keys, Next, Source, TEAM, Version};

use crate::server::File;
use crate::support::{Answer, App, World, setup};

/// Says where the app stands that the test below starts.
const WORLD: &str = "WRENSMITH_RELEASE_WORLD";

/// Updates itself at its end. The other test starts it, and otherwise it does nothing.
#[test]
fn an_older_app() -> Answer {
    let Ok(world) = env::var(WORLD) else {
        return Ok(());
    };
    let lines: Vec<&str> = world.lines().collect();
    let [address, versions, _, folder, installed] = lines[..] else {
        return Err("no world".into());
    };
    let source = Source {
        address: address.into(),
        versions: Keys {
            key: versions.into(),
            other: None,
        },
        packages: Keys::of_packages(),
        app: "eu.wrensmith.Wrensmith".into(),
        line: "0.x".into(),
    };
    let folders = Folders::inside(Path::new(folder), Build::Release);
    // Below the version of every test release.
    let mut setup = setup(Version::new(0, 0, 0), source, folders, installed.into())?;
    // As in the app itself, Apple has to vouch for our team.
    setup.team = Some(TEAM.to_owned());
    assert_eq!(App::open(setup).update(Next::End)?, None);
    Ok(())
}

/// Only the address of the files and the key of the file about versions are of this test.
#[test]
#[ignore = "WRENSMITH_RELEASE has to name a folder that release.sh fetched, and it installs what is in there"]
#[expect(
    clippy::disallowed_types,
    reason = "the test starts the app that it stands for, and the one that it installed"
)]
fn an_older_app_updates_itself_from_a_release() -> Answer {
    let release = PathBuf::from(env::var_os("WRENSMITH_RELEASE").ok_or("no release")?);
    let mut told: Value = serde_json::from_slice(&fs::read(release.join("versions.json"))?)?;
    let version = told["version"].as_str().ok_or("no version")?.to_owned();
    let mut world = World::empty()?;
    if cfg!(windows) {
        let data = env::var_os("LOCALAPPDATA").ok_or("no folder")?;
        world.app = PathBuf::from(data).join(r"Programs\Wrensmith\wrensmith.exe");
    }
    for asset in told["assets"].as_array_mut().ok_or("no files")? {
        let name = asset["name"].as_str().ok_or("no name")?.to_owned();
        asset["url"] = format!("{}/{name}", world.server.address).into();
        world
            .server
            .serve(&name, File::Whole(fs::read(release.join(&name))?));
    }
    world.tell(&told)?;

    // On Windows the installer waits for the end of the app.
    let output = std::process::Command::new(env::current_exe()?)
        .args(["--exact", "release::an_older_app", "--nocapture"])
        .env(WORLD, world.description())
        .output()?;
    assert!(output.status.success(), "{output:?}");
    #[cfg(windows)]
    crate::installing::wait_for_the_installer(world.folders().cache())?;

    let program = if cfg!(target_os = "macos") {
        world.app.join("Contents/MacOS/wrensmith")
    } else {
        world.app
    };
    let done = std::process::Command::new(program)
        .arg("--version")
        .output()?;
    let said = String::from_utf8(done.stdout)?;
    assert_eq!(said.trim(), format!("wrensmith {version}"));
    Ok(())
}
