// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person can choose, and who may update the app.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use minisign::PublicKey;
use serde_json::json;
use wrensmith_update::{Asked, Keeper, Keys, Next, State};

use crate::support::{Answer, App, NEW, OLD, PACKAGE, World, setup};

fn world() -> Result<World, Box<dyn std::error::Error>> {
    let world = World::empty()?;
    world.offer(b"package".to_vec(), &json!({}))?;
    Ok(world)
}

#[test]
fn a_skipped_version_stays_away_until_a_person_asks() -> Answer {
    let world = world()?;
    let app = world.start(OLD)?;
    app.check(Asked::ByApp)?;
    app.updates.skip();
    assert!(matches!(app.rest()?, State::Declined(offer) if offer.version == NEW));
    drop(app);
    let app = world.start(OLD)?;
    assert!(matches!(app.check(Asked::ByApp)?, State::Declined(_)));
    assert!(matches!(app.check(Asked::ByPerson)?, State::Offered(_)));
    world.offer(b"package".to_vec(), &json!({"version": "0.2.1"}))?;
    assert!(matches!(app.check(Asked::ByApp)?, State::Offered(_)));
    Ok(())
}

#[test]
fn later_is_a_day() -> Answer {
    let world = world()?;
    let app = world.start(OLD)?;
    let now = SystemTime::now();
    app.updates.check(Asked::ByApp, now);
    app.rest()?;
    app.updates.remind_later(now);
    assert!(matches!(app.rest()?, State::Declined(_)));
    let hours = |hours| now + Duration::from_hours(hours);
    app.updates.check(Asked::ByApp, hours(23));
    assert!(matches!(app.rest()?, State::Declined(_)));
    app.updates.check(Asked::ByApp, hours(24));
    assert!(matches!(app.rest()?, State::Offered(_)));
    Ok(())
}

#[test]
fn an_app_of_a_package_manager_only_tells() -> Answer {
    let world = world()?;
    let app = PathBuf::from("/snap/wrensmith/12/wrensmith");
    let app = App::open(setup(OLD, world.source(), world.folders(), app)?);
    assert!(
        matches!(app.updates.keeper(), Keeper::Manager { command: Some(command), .. } if command.contains("wrensmith")),
        "{:?}",
        app.updates.keeper()
    );
    app.check(Asked::ByPerson)?;
    app.updates.download();
    assert!(matches!(app.updates.state(), State::Offered(_)));
    assert_eq!(world.server.asked_for(PACKAGE), 0);
    Ok(())
}

#[test]
fn a_program_that_somebody_built_replaces_nothing() -> Answer {
    let world = world()?;
    let mut setup = setup(OLD, world.source(), world.folders(), PathBuf::new())?;
    setup.installed = None;
    let app = App::open(setup);
    assert_eq!(*app.updates.keeper(), Keeper::Unknown);
    app.check(Asked::ByPerson)?;
    app.updates.download();
    assert!(matches!(app.updates.state(), State::Offered(_)));
    Ok(())
}

#[test]
fn an_end_without_a_new_version_does_nothing() -> Answer {
    let world = world()?;
    let app = world.start(OLD)?;
    assert_eq!(app.updates.put_in_place(Next::StartAgain)?, None);
    app.check(Asked::ByPerson)?;
    assert_eq!(app.updates.put_in_place(Next::End)?, None);
    assert_eq!(world.installed()?, "0.1.0");
    Ok(())
}

/// minisign 2 makes keys of another kind without a word, and no app could read those.
#[test]
fn our_two_keys_are_ed25519_and_differ() -> Answer {
    let (packages, versions) = (Keys::of_packages(), Keys::of_versions());
    assert_ne!(packages.key, versions.key);
    for keys in [packages, versions] {
        PublicKey::from_base64(&keys.key)?;
        // The two letters stand for "Ed", the first bytes of a key of this kind.
        assert!(keys.key.starts_with("RW"), "{}", keys.key);
        assert_eq!(keys.other, None);
    }
    Ok(())
}
