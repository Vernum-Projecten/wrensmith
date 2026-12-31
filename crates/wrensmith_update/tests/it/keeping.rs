// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Who looks after a copy of the app. This test itself stands for the app, in each form that ours has.

#![cfg_attr(
    unix,
    expect(clippy::disallowed_types, reason = "the test starts the app")
)]

use std::env;

use crate::support::{Answer, App, OLD, World, setup};

/// Holds what the copy has to say about itself.
const KEEPER: &str = "WRENSMITH_KEEPER";

/// The tests below start it from a package, and so does `packaging/windows/try.ps1`.
#[test]
#[ignore = "WRENSMITH_KEEPER has to say who it is"]
fn who_looks_after_this_copy() -> Answer {
    let world = World::empty()?;
    let mut setup = setup(OLD, world.source(), world.folders(), world.app.clone())?;
    setup.installed = None;
    let keeper = App::open(setup).updates.keeper();
    assert_eq!(format!("{keeper:?}"), env::var(KEEPER)?);
    Ok(())
}

#[cfg(unix)]
fn says(program: &std::path::Path, keeper: &str) -> Answer {
    let done = std::process::Command::new(program)
        .args([
            "--ignored",
            "--exact",
            "keeping::who_looks_after_this_copy",
            "--nocapture",
        ])
        .env(KEEPER, keeper)
        .output()?;
    let said = String::from_utf8_lossy(&done.stdout);
    if done.status.success() && said.contains("1 passed") {
        return Ok(());
    }
    Err(format!("{} is not {keeper}: {done:?}", program.display()).into())
}

/// Somebody built it, and our team did not sign it.
#[cfg(target_os = "macos")]
#[test]
fn an_app_without_our_signature_does_not_replace_itself() -> Answer {
    let folder = tempfile::tempdir()?;
    let app = crate::package::app(folder.path(), "0.1.0")?;
    let program = app.join("Contents/MacOS/wrensmith");
    std::fs::copy(env::current_exe()?, &program)?;
    says(&program, "Elsewhere")?;
    crate::package::macos::tool(
        "codesign",
        &["--force", "--sign", "-", app.to_str().ok_or("no text")?],
    )?;
    says(&program, "Elsewhere")
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "it needs the tools of packaging/linux/tools.sh"]
fn a_real_appimage_replaces_itself() -> Answer {
    use std::fs::{self, Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt as _;
    let folder = tempfile::tempdir()?;
    let me = env::current_exe()?;
    let made = crate::trying::appimage(folder.path(), me.to_str().ok_or("no text")?)?;
    let place = folder.path().join("apps");
    fs::create_dir_all(&place)?;
    let app = place.join("Any name");
    fs::write(&app, made)?;
    set_permissions(&app, Permissions::from_mode(0o755))?;
    says(&app, "App")?;
    set_permissions(&place, Permissions::from_mode(0o555))?;
    let told = says(&app, "Elsewhere");
    set_permissions(&place, Permissions::from_mode(0o755))?;
    told
}

/// It installs a small package with the name of ours, and removes it.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "it installs a .deb for the whole computer, with sudo"]
fn only_our_deb_that_dpkg_knows_is_a_deb() -> Answer {
    use std::fs;
    use std::path::Path;
    fn tool(words: &[&str]) -> Answer {
        let done = std::process::Command::new("sudo").args(words).output()?;
        if done.status.success() {
            return Ok(());
        }
        Err(format!("{words:?}: {done:?}").into())
    }
    const CONTROL: &str = "Package: wrensmith\nVersion: 0.0.1\nArchitecture: amd64\n\
        Maintainer: Wrensmith contributors <info@vernumprojecten.nl>\nDescription: a test\n";
    let folder = tempfile::tempdir()?;
    let deb = folder.path().join("deb");
    let programs = deb.join("usr/lib/wrensmith");
    fs::create_dir_all(&programs)?;
    fs::create_dir_all(deb.join("DEBIAN"))?;
    fs::write(deb.join("DEBIAN/control"), CONTROL)?;
    fs::copy(env::current_exe()?, programs.join("wrensmith"))?;
    // Somebody took the files out of our package.
    fs::write(programs.join("deb-package"), "")?;
    says(&programs.join("wrensmith"), "Elsewhere")?;

    let package = folder.path().join("wrensmith.deb");
    let (deb, package) = (
        deb.to_str().ok_or("no text")?,
        package.to_str().ok_or("no text")?,
    );
    tool(&["dpkg-deb", "--root-owner-group", "--build", deb, package])?;
    tool(&["dpkg", "--install", package])?;
    let told = says(Path::new("/usr/lib/wrensmith/wrensmith"), "DebPackage");
    tool(&["dpkg", "--purge", "wrensmith"])?;
    told
}
