// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person can choose, and who may update the app.

use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use minisign::PublicKey;
use serde_json::json;
use wrensmith_update::{Asked, Keeper, Keys, Next, State};

use crate::support::{Answer, App, NEW, OLD, PACKAGE, World, setup};

fn world() -> Result<World, Box<dyn Error>> {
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

/// The program of this test came in no form of ours.
#[test]
fn a_copy_that_came_in_another_way_replaces_nothing() -> Answer {
    let world = world()?;
    let mut setup = setup(OLD, world.source(), world.folders(), PathBuf::new())?;
    setup.installed = None;
    only_tells(&world, &App::open(setup))
}

/// Somebody else put the app there, such as an `AppImage` in `/opt`.
#[cfg(unix)]
#[test]
fn a_copy_in_a_folder_of_somebody_else_replaces_nothing() -> Answer {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt as _;
    let world = world()?;
    let folder = world.app.parent().ok_or("no folder")?;
    set_permissions(folder, Permissions::from_mode(0o555))?;
    let told = world.start(OLD).and_then(|app| only_tells(&world, &app));
    set_permissions(folder, Permissions::from_mode(0o755))?;
    told
}

/// It has no package for this computer in mind, so it also hears of a version that has none.
fn only_tells(world: &World, app: &App) -> Answer {
    assert_eq!(app.updates.keeper(), Keeper::Elsewhere);
    world.publish(&json!({"url": "https://a", "os": "other"}), &json!({}))?;
    let offer = crate::support::offered(app.check(Asked::ByPerson)?)?;
    assert_eq!(
        (&offer.version, offer.size, &offer.deb),
        (&NEW, None, &None)
    );
    app.updates.download();
    assert!(matches!(app.updates.state(), State::Offered(_)));
    assert_eq!(world.server.asked_for(PACKAGE), 0);
    app.updates.skip();
    assert!(matches!(app.updates.state(), State::Declined(_)));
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

/// Its disk image and the copy that macOS makes cannot be changed.
#[cfg(target_os = "macos")]
#[test]
fn an_app_that_nobody_moved_says_so_before_a_download() -> Answer {
    let world = world()?;
    let place = world.path().join("AppTranslocation/d");
    std::fs::create_dir_all(&place)?;
    let app = crate::package::app(&place, "0.1.0")?;
    let app = App::open(setup(OLD, world.source(), world.folders(), app)?);
    assert_eq!(app.updates.keeper(), Keeper::Unmoved);
    assert!(matches!(app.check(Asked::ByPerson)?, State::Offered(_)));
    app.updates.download();
    assert!(matches!(app.updates.state(), State::Offered(_)));
    Ok(())
}
