// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Downloads that go well, slowly or wrong.

use std::fs;
use std::time::{Duration, Instant};

use serde_json::json;
use wrensmith_update::{Asked, Problem, State, Step};

use crate::package;
use crate::server::File;
use crate::support::{Answer, App, Key, OLD, PACKAGE, World, failed, hex};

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
    let refused = |signature: Option<String>, served: &[u8]| -> Answer {
        let asset = json!({
            "name": format!("a.{}", package::FORMAT),
            "url": format!("{}/{PACKAGE}", world.server.address),
            "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "format": package::FORMAT, "signature": signature, "sha256": hex(served),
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
        Ok(())
    };
    let comment = "version:0.2.0 file:package";
    refused(None, &package)?;
    refused(Some(Key::new()?.sign(&package, comment)?), &package)?;
    let ours = world.packages.sign(&package, comment)?;
    refused(Some(ours), &[8; 1000])?;
    let old = world
        .packages
        .sign(&package, "version:0.1.5 file:package")?;
    refused(Some(old), &package)?;
    let without = world.packages.sign(&package, "file:package")?;
    refused(Some(without), &package)
}

#[test]
fn a_folder_for_downloads_that_cannot_be_made_says_so() -> Answer {
    let world = World::new()?;
    let cache = world.folders().cache().to_owned();
    fs::create_dir_all(&cache)?;
    fs::write(cache.join("update"), "in the way")?;
    let (step, _) = failed(world.start(OLD)?.fetch()?)?;
    assert_eq!(step, Step::Download);
    assert_eq!(world.server.asked_for(PACKAGE), 0);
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
        (&*world.server.address, "Ready"),
        ("http://127.0.0.8:9", "NoAnswer"),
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
