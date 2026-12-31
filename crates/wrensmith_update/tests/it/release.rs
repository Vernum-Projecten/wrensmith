// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An older app that takes the files of a real release, before anybody else sees them.
//! `.github/workflows/release.yml` starts it.

use std::error::Error;
use std::path::PathBuf;
use std::{env, fs};

use serde_json::Value;
use wrensmith_update::{Keys, Next, State, TEAM, Version};

use crate::server::File;
use crate::support::{Answer, App, World, setup};

/// Only the address of the files and the key of the file about versions are of this test.
#[test]
#[ignore = "WRENSMITH_RELEASE has to name a folder that release.sh fetched, and it installs what is in there"]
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
        let bytes = fs::read(release.join(&name))?;
        world.server.serve(&name, File::Whole(bytes));
    }
    world.tell(&told)?;

    let mut source = world.source();
    source.packages = Keys::of_packages();
    "eu.wrensmith.Wrensmith".clone_into(&mut source.app);
    let runs = Version::new(0, 0, 0);
    let mut setup = setup(runs, source, world.folders(), world.app.clone())?;
    // As in the app itself, Apple has to vouch for our team.
    setup.team = Some(TEAM.to_owned());
    let app = App::open(setup);
    let state = app.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    app.updates
        .put_in_place(Next::End)
        .map_err(|problem| problem.whole())?;
    #[cfg(windows)]
    crate::installing::wait_for_the_installer(world.folders().cache())?;
    assert_eq!(says(&world)?, format!("wrensmith {version}"));
    Ok(())
}

/// Starts the app that is installed now.
#[expect(clippy::disallowed_types, reason = "the test starts the app")]
fn says(world: &World) -> Result<String, Box<dyn Error>> {
    let program = if cfg!(target_os = "macos") {
        world.app.join("Contents/MacOS/wrensmith")
    } else {
        world.app.clone()
    };
    let done = std::process::Command::new(program)
        .arg("--version")
        .output()?;
    Ok(String::from_utf8(done.stdout)?.trim().to_owned())
}
