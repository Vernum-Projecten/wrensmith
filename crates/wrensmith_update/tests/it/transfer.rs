// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Downloads that go well, slowly or wrong.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::json;
use wrensmith_update::{Asked, Problem, State, Step};

use crate::package;
use crate::server::File;
use crate::support::{Answer, App, Key, NEW, OLD, PACKAGE, World, failed, hex};

#[test]
fn the_interface_hears_every_step_in_order() -> Answer {
    let world = World::new()?;
    let app = world.start(OLD)?;
    app.check(Asked::ByPerson)?;
    app.updates.download();
    let (_, states) = app.until(|state| matches!(state, State::Ready(_)))?;
    let mut last = 0;
    let mut reports = 0;
    for state in &states {
        if let State::Downloading { amount, .. } = state {
            assert!(amount.done >= last, "{states:?}");
            assert!(amount.total.is_some());
            last = amount.done;
            reports += 1;
        }
    }
    assert!(reports > 4, "{states:?}");
    assert!(matches!(states.last(), Some(State::Preparing(_))));
    // Nothing takes its place before the end.
    assert_eq!(world.installed()?, "0.1.0");
    Ok(())
}

#[test]
fn a_slow_download_can_be_stopped_at_once_and_begun_again() -> Answer {
    let world = World::empty()?;
    let package = package::package(world.path(), "0.2.0")?;
    world.offer(package.clone(), &json!({}))?;
    let (held, gate) = File::held(package.clone());
    world.server.serve(PACKAGE, held);
    let app = world.start(OLD)?;
    app.check(Asked::ByPerson)?;
    app.updates.download();
    app.until(|state| matches!(state, State::Downloading { amount, .. } if amount.done > 0))?;
    let begin = Instant::now();
    app.updates.stop();
    assert!(matches!(app.updates.state(), State::Offered(_)));
    assert!(begin.elapsed() < Duration::from_secs(1));
    world.server.serve(PACKAGE, File::Whole(package));
    app.updates.download();
    drop(gate);
    app.until(|state| matches!(state, State::Ready(_)))?;
    Ok(())
}

#[test]
fn a_download_goes_on_where_the_connection_broke() -> Answer {
    let world = World::empty()?;
    let package = package::package(world.path(), "0.2.0")?;
    world.offer(package.clone(), &json!({}))?;
    world.server.serve(PACKAGE, File::CutOnce(package));
    let app = world.start(OLD)?;
    let state = app.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    assert_eq!(world.server.asked_for(PACKAGE), 2);
    Ok(())
}

#[test]
fn a_download_that_always_breaks_or_is_not_there_is_no_answer() -> Answer {
    let world = World::empty()?;
    world.offer(vec![7; 300_000], &json!({}))?;
    let app = world.start(OLD)?;
    world.server.serve(PACKAGE, File::Cut(vec![7; 300_000]));
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Download);
    assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    world.server.remove(PACKAGE);
    // The version can be tried again from here.
    app.updates.download();
    let (_, problem) = failed(app.rest()?)?;
    assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    assert_eq!(world.installed()?, "0.1.0");
    Ok(())
}

#[test]
fn a_package_that_we_did_not_sign_for_this_version_is_refused() -> Answer {
    let world = World::empty()?;
    let package = vec![7; 1000];
    // `Seal` has a test for each of them alone. Here they go the whole way.
    let refused = |signature: Option<String>, served: &[u8], wanted: &str| -> Answer {
        let asset = json!({
            "name": format!("a.{}", package::FORMAT),
            "url": format!("{}/{PACKAGE}", world.server.address),
            "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "format": package::FORMAT, "signature": signature, "sha256": hex(served),
            "size": served.len(),
        });
        world.publish(&asset, &json!({}))?;
        world.server.serve(PACKAGE, File::Whole(served.to_vec()));
        let app = world.start(OLD)?;
        let state = app.check(Asked::ByPerson)?;
        let state = if matches!(state, State::Offered(_)) {
            app.updates.download();
            app.rest()?
        } else {
            state
        };
        let (_, problem) = failed(state)?;
        assert!(matches!(*problem, Problem::NotTrusted(_)), "{problem:?}");
        assert!(problem.whole().contains(wanted), "{problem:?}");
        Ok(())
    };
    let comment = "version:0.2.0 file:package";
    refused(None, &package, "without a signature")?;
    let stranger = Key::new()?.sign(&package, comment)?;
    refused(Some(stranger), &package, "none of our keys")?;
    let ours = world.packages.sign(&package, comment)?;
    refused(Some(ours), &[8; 1000], "ignature")?;
    let old = world
        .packages
        .sign(&package, "version:0.1.5 file:package")?;
    refused(Some(old), &package, "for version \"0.1.5\"")?;
    let without = world.packages.sign(&package, "file:package")?;
    refused(Some(without), &package, "does not name one version")
}

#[test]
fn a_folder_for_downloads_that_cannot_be_made_says_so() -> Answer {
    let world = World::new()?;
    let cache = world.folders().cache().to_owned();
    fs::create_dir_all(&cache)?;
    fs::write(cache.join("update"), "in the way")?;
    let (step, problem) = failed(world.start(OLD)?.fetch()?)?;
    assert_eq!(step, Step::Download);
    assert!(matches!(*problem, Problem::NotAFolder(_)), "{problem:?}");
    assert_eq!(world.server.asked_for(PACKAGE), 0);
    Ok(())
}

/// It is another folder than the one of the app, so the message has to name it.
#[cfg(unix)]
#[test]
fn a_folder_for_downloads_of_somebody_else_has_its_own_message() -> Answer {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt as _;
    let world = World::new()?;
    let cache = world.folders().cache().to_owned();
    fs::create_dir_all(&cache)?;
    set_permissions(&cache, Permissions::from_mode(0o500))?;
    let state = world.start(OLD)?.fetch();
    set_permissions(&cache, Permissions::from_mode(0o700))?;
    let (step, problem) = failed(state?)?;
    assert_eq!(step, Step::Download);
    assert!(
        matches!(&*problem, Problem::NoFolder { folder, .. } if *folder == cache.join("update")),
        "{problem:?}"
    );
    Ok(())
}

/// Also when the folder was there before, or somebody else in the group can write what this user makes.
#[cfg(unix)]
#[test]
fn only_this_user_can_change_a_download() -> Answer {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt as _;
    let world = World::new()?;
    let folder = world.folders().cache().join("update");
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("eu-wrensmith-update-package.part"), "theirs")?;
    set_permissions(&folder, Permissions::from_mode(0o775))?;
    let state = world.start(OLD)?.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    let rights = |path: &std::path::Path| -> std::io::Result<u32> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o777)
    };
    assert_eq!(rights(&folder)?, 0o700);
    let mut files = 0;
    for entry in fs::read_dir(&folder)? {
        let path = entry?.path();
        assert_eq!(rights(&path)?, 0o600, "{}", path.display());
        files += 1;
    }
    assert_eq!(files, 3);
    // Whoever opens it to others lets the next start trust nothing in it.
    set_permissions(&folder, Permissions::from_mode(0o770))?;
    let app = world.start(OLD)?;
    assert!(matches!(app.updates.state(), State::Unknown));
    assert_eq!(fs::read_dir(&folder)?.count(), 0);
    Ok(())
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) -> Answer {
    Ok(std::os::unix::fs::symlink(to, at)?)
}

/// A junction, which each user of Windows can make.
#[cfg(windows)]
#[expect(
    clippy::disallowed_types,
    reason = "only a command of Windows makes one"
)]
fn link(to: &Path, at: &Path) -> Answer {
    let done = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .args([at, to])
        .output()?;
    assert!(done.status.success(), "{done:?}");
    Ok(())
}

/// A person moved the folder and left a link, or somebody else made one. What it leads to is not ours, also when
/// something in there has a name of ours.
#[test]
fn nothing_behind_a_link_is_touched() -> Answer {
    let world = World::new()?;
    // A version is ready, so that a start has all reasons to remove something.
    let state = world.start(OLD)?.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    let folder = world.folders().cache().join("update");
    let documents = world.path().join("Documents");
    fs::rename(&folder, &documents)?;
    for name in ["holiday", "eu-wrensmith-update-trial-summer"] {
        fs::create_dir_all(documents.join(name))?;
        fs::write(documents.join(name).join("beach"), name)?;
    }
    link(&documents, &folder)?;
    let all = || -> Result<Vec<_>, Box<dyn std::error::Error>> {
        let mut all = Vec::new();
        for entry in fs::read_dir(&documents)? {
            let path = entry?.path();
            let inside = if path.is_dir() {
                path.join("beach")
            } else {
                path
            };
            all.push((inside.clone(), fs::read(inside)?));
        }
        all.sort();
        Ok(all)
    };
    let before = all()?;
    // One start with that version, one that is as new already, and one after a version that began to take its place.
    let app = world.start(OLD)?;
    assert!(matches!(app.updates.state(), State::Unknown));
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Download);
    assert!(
        matches!(&*problem, Problem::NotAFolder(at) if *at == folder),
        "{problem:?}"
    );
    drop(app);
    drop(world.start(NEW)?);
    let memory = world.folders().data().join("updates.json");
    for runs in [OLD, NEW] {
        let mut said: serde_json::Value = serde_json::from_slice(&fs::read(&memory)?)?;
        said["placing"] = "0.2.0".into();
        fs::write(&memory, said.to_string())?;
        drop(world.start(runs)?);
    }
    assert_eq!(all()?, before);
    assert!(fs::symlink_metadata(&folder).is_ok(), "the link is gone");
    Ok(())
}

/// There another user could change the script that installs the new version.
#[cfg(windows)]
#[test]
fn a_cache_that_leads_out_of_the_profile_is_refused() -> Answer {
    let world = World::new()?;
    let home = std::env::home_dir().ok_or("no home folder")?;
    let elsewhere = tempfile::tempdir_in(home)?;
    let cache = world.folders().cache().to_owned();
    fs::create_dir_all(cache.parent().ok_or("no folder")?)?;
    link(elsewhere.path(), &cache)?;
    let (step, problem) = failed(world.start(OLD)?.fetch()?)?;
    assert_eq!(step, Step::Download);
    let folder = cache.join("update");
    assert!(
        matches!(&*problem, Problem::OutsideOfTheProfile(at) if *at == folder),
        "{problem:?}"
    );
    Ok(())
}

const PROXY: &str = "WRENSMITH_TEST_PROXY";

/// The test below starts it, and otherwise it does nothing.
#[test]
fn an_app_behind_a_proxy() -> Answer {
    let (Ok(world), Ok(wanted)) = (std::env::var(PROXY), std::env::var("WRENSMITH_TEST_WANTED"))
    else {
        return Ok(());
    };
    let app = App::described(&world)?;
    let state = app.check(Asked::ByPerson)?;
    if wanted == "NoAnswer" {
        let (_, problem) = failed(state)?;
        assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
        return Ok(());
    }
    app.updates.download();
    let state = app.rest()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    Ok(())
}

/// Nobody listens at the address of the versions, so only the proxy can have given them.
#[test]
#[expect(
    clippy::disallowed_types,
    reason = "a proxy stands in the environment of a whole program"
)]
fn a_proxy_in_the_environment_is_asked() -> Answer {
    const NOBODY: &str = "http://127.0.0.9:9";
    let world = World::empty()?;
    let package = package::package(world.path(), "0.2.0")?;
    let signature = world
        .packages
        .sign(&package, "version:0.2.0 file:package")?;
    let asset = json!({
        "url": format!("{NOBODY}/{PACKAGE}"), "size": package.len(),
        "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
        "format": package::FORMAT, "signature": signature, "sha256": hex(&package),
    });
    world.publish(&asset, &json!({}))?;
    world.server.serve(PACKAGE, File::Whole(package));
    let described = world.description().replace(&world.server.address, NOBODY);
    for (proxy, wanted) in [
        ("http://127.0.0.8:9", "NoAnswer"),
        (&*world.server.address, "Ready"),
    ] {
        let mut command = std::process::Command::new(std::env::current_exe()?);
        for name in ["HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY"] {
            command.env_remove(name).env_remove(name.to_lowercase());
        }
        let done = command
            .args(["--exact", "transfer::an_app_behind_a_proxy", "--nocapture"])
            .env("ALL_PROXY", proxy)
            .env(PROXY, &described)
            .env("WRENSMITH_TEST_WANTED", wanted)
            .output()?;
        assert!(done.status.success(), "{wanted}: {done:?}");
    }
    assert_eq!(world.server.asked_for(PACKAGE), 1);
    Ok(())
}
