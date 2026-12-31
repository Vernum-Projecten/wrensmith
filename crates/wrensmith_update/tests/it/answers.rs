// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says about the file about versions.

use std::net::TcpListener;
use std::time::SystemTime;

use serde_json::json;
use wrensmith_update::{Asked, Fits, Keeper, Problem, Source, State, Step, Version};

use crate::server::File;
use crate::support::{Answer, App, Key, NEW, OLD, PACKAGE, World, failed, offered, setup};

#[test]
fn a_new_version_comes_with_every_change_since_ours() -> Answer {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    let app = world.start(OLD)?;
    assert_eq!(app.updates.keeper(), Keeper::App);
    let offer = offered(app.check(Asked::ByPerson)?)?;
    assert_eq!((&offer.version, offer.size), (&NEW, Some(7)));
    assert!(offer.released.is_some());
    assert_eq!(offer.fits, Fits::Unknown);
    let changes: Vec<_> = offer
        .changes
        .iter()
        .map(|change| (change.version.to_string(), &*change.text))
        .collect();
    assert_eq!(
        changes,
        [("0.2.0".to_owned(), "New"), ("0.1.5".to_owned(), "Better")]
    );
    assert_eq!(world.server.asked_for(PACKAGE), 0);
    Ok(())
}

/// Reads what every installed app reads. The checks at night run it on each system, once there is a release.
#[test]
#[ignore = "WRENSMITH_NEWEST has to name the newest release, and this asks wrensmith.eu"]
fn the_website_tells_the_newest_version() -> Answer {
    let newest: Version = std::env::var("WRENSMITH_NEWEST")?.parse()?;
    let world = World::empty()?;
    // Before the first version of the line, which can be the newest one.
    let runs: Version = format!("{}.0.0-0", newest.major).parse()?;
    let source = Source::of_wrensmith(&runs);
    let app = App::open(setup(runs, source, world.folders(), world.app.clone())?);
    let offer = offered(app.check(Asked::ByPerson)?)?;
    assert_eq!(offer.version, newest);
    assert_eq!(offer.fits, Fits::Yes);
    assert!(offer.size.is_some() && !offer.changes.is_empty());
    Ok(())
}

#[test]
fn nothing_newer_is_an_answer_too() -> Answer {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    for version in [NEW, Version::new(0, 3, 0)] {
        let app = world.start(version)?;
        assert!(matches!(app.check(Asked::ByPerson)?, State::Newest { .. }));
        assert!(app.updates.last_checked().is_some());
        assert!(!app.updates.is_due(SystemTime::now()));
    }
    Ok(())
}

#[test]
fn without_a_connection_a_person_hears_it_and_the_app_itself_is_quiet() -> Answer {
    let world = World::empty()?;
    // Nobody listens at this address any more.
    let address = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let mut source = world.source();
    source.address = format!("http://{address}/versions.json");
    let app = App::open(setup(OLD, source, world.folders(), world.app.clone())?);
    assert!(matches!(app.check(Asked::ByApp)?, State::Unknown));
    let (step, problem) = failed(app.check(Asked::ByPerson)?)?;
    assert_eq!(step, Step::Check);
    assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    assert!(app.updates.is_due(SystemTime::now()));
    Ok(())
}

#[test]
fn a_missing_file_or_signature_is_no_answer() -> Answer {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    let app = world.start(OLD)?;
    for name in ["versions.json.minisig", "versions.json"] {
        world.server.remove(name);
        let (_, problem) = failed(app.check(Asked::ByPerson)?)?;
        assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    }
    Ok(())
}

#[test]
fn a_file_of_a_stranger_or_a_changed_one_is_refused() -> Answer {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    let app = world.start(OLD)?;
    let refused = |what: &str| -> Answer {
        let (_, problem) = failed(app.check(Asked::ByPerson)?)?;
        assert!(
            matches!(*problem, Problem::NotTrusted(_)),
            "{what}: {problem:?}"
        );
        Ok(())
    };
    world
        .server
        .serve("versions.json", File::Whole(b"{}".to_vec()));
    refused("changed")?;
    let signature = Key::new()?.sign(b"{}", "file:versions.json")?;
    world
        .server
        .serve("versions.json.minisig", File::Whole(signature.into_bytes()));
    refused("a stranger")?;
    world
        .server
        .serve("versions.json.minisig", File::Whole(Vec::new()));
    refused("no signature")
}

/// The signature is right, so only the size can be the reason.
#[test]
fn a_file_about_versions_that_is_far_too_large_is_no_answer() -> Answer {
    let world = World::empty()?;
    let asset = json!({"url": "https://a", "os": "other"});
    world.publish(&asset, &json!({"notes": "a".repeat(5 * 1024 * 1024)}))?;
    let (_, problem) = failed(world.start(OLD)?.check(Asked::ByPerson)?)?;
    assert!(matches!(*problem, Problem::NoAnswer(_)), "{problem:?}");
    Ok(())
}

#[test]
fn an_empty_key_trusts_nobody() -> Answer {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    let mut source = world.source();
    source.versions.key.clear();
    let app = App::open(setup(OLD, source, world.folders(), world.app.clone())?);
    let (_, problem) = failed(app.check(Asked::ByPerson)?)?;
    assert!(matches!(*problem, Problem::NotTrusted(_)), "{problem:?}");
    Ok(())
}

#[test]
fn a_second_key_counts_while_we_change_from_one_to_the_other() -> Answer {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    let mut source = world.source();
    source.versions.other = Some(source.versions.key.clone());
    source.versions.key = Key::new()?.public().key;
    let app = App::open(setup(OLD, source, world.folders(), world.app.clone())?);
    assert!(matches!(app.check(Asked::ByPerson)?, State::Offered(_)));
    Ok(())
}

#[test]
fn a_version_for_a_newer_system_is_shown_and_not_downloaded() -> Answer {
    let world = World::empty()?;
    let needs = |oldest: &str| {
        let asset = json!({
            "name": "a", "url": format!("{}/{PACKAGE}", world.server.address),
            "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "format": crate::package::FORMAT, "size": 7, "signature": "none", "sha256": "0".repeat(64),
            "minimum_os_version": oldest,
        });
        world.publish(&asset, &json!({}))
    };
    let app = world.start(OLD)?;
    needs("99999.0")?;
    let offer = offered(app.check(Asked::ByPerson)?)?;
    assert!(matches!(offer.fits, Fits::Needs { .. }), "{offer:?}");
    app.updates.download();
    assert!(matches!(app.updates.state(), State::Offered(_)));
    needs("1.0")?;
    let offer = offered(app.check(Asked::ByPerson)?)?;
    assert_eq!(offer.fits, Fits::Yes);
    Ok(())
}

#[test]
fn two_checks_at_once_are_one() -> Answer {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    let (held, gate) = File::held(b"{}".to_vec());
    world.server.serve("versions.json", held);
    let app = world.start(OLD)?;
    app.updates.check(Asked::ByApp, SystemTime::now());
    app.until(|state| matches!(state, State::Checking { .. }))?;
    app.updates.check(Asked::ByPerson, SystemTime::now());
    app.updates.download();
    drop(gate);
    let (_, more) = app.until(|state| !state.is_busy())?;
    assert!(more.is_empty(), "{more:?}");
    assert_eq!(world.server.asked_for("versions.json"), 1);
    Ok(())
}
