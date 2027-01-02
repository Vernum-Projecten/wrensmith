// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person can choose, and who may update the app.

use std::error::Error;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use minisign::PublicKey;
use wrensmith_update::{Asked, Keeper, Keys, Next, State};

use crate::package::package;
use crate::support::{Answer, App, NEW, OLD, PACKAGE, World, offered, setup};

fn world() -> Result<World, Box<dyn Error>> {
    let world = World::empty()?;
    world.offer(b"package".to_vec())?;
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
    world.offer_as("0.2.1", b"package".to_vec())?;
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

/// A switch in the settings says it, and it can change at any moment.
#[test]
fn a_test_version_comes_and_goes_with_the_wish_for_it() -> Answer {
    let world = World::empty()?;
    world.offer_as("0.3.0-rc.1", package(world.path(), "0.3.0-rc.1")?)?;
    let app = world.start(OLD)?;
    assert!(matches!(app.check(Asked::ByPerson)?, State::Newest { .. }));
    assert!(!app.updates.is_due(SystemTime::now()));

    app.updates.take_test_versions(true);
    assert!(
        app.updates.is_due(SystemTime::now()),
        "it is another question"
    );
    assert!(
        matches!(app.fetch()?, State::Ready(offer) if offer.version.to_string() == "0.3.0-rc.1")
    );
    assert!(!app.updates.is_due(SystemTime::now()));
    drop(app);

    // The next start has the wish from the settings.
    let wanted = |has_tests| -> Result<App, Box<dyn Error>> {
        let mut setup = setup(OLD, world.source(), world.folders(), world.app.clone())?;
        setup.source.has_tests = has_tests;
        Ok(App::open(setup))
    };
    let app = wanted(true)?;
    assert!(matches!(app.rest()?, State::Ready(_)));
    app.updates.take_test_versions(false);
    assert!(matches!(app.rest()?, State::Unknown));
    assert_eq!(
        app.updates
            .put_in_place(Next::End)
            .map_err(|problem| problem.whole())?,
        None
    );
    assert_eq!(world.installed()?, "0.1.0");
    // Its files go a moment later, and the next start would still find them.
    let ready = world
        .folders()
        .cache()
        .join("update/eu-wrensmith-update-ready.json");
    let begin = Instant::now();
    while ready.exists() {
        assert!(begin.elapsed() < Duration::from_mins(1), "the files stay");
        thread::sleep(Duration::from_millis(20));
    }
    drop(app);

    let app = wanted(true)?;
    assert!(matches!(app.fetch()?, State::Ready(_)));
    // The installer of Windows has tests of its own, in `installing`.
    if cfg!(not(windows)) {
        let next = app.updates.put_in_place(Next::End);
        assert_eq!(next.map_err(|problem| problem.whole())?, None);
        assert_eq!(world.installed()?, "0.3.0-rc.1");
    }
    drop(app);
    // Who has one and wants no more keeps it, and gets the finished one.
    let app = world.start("0.3.0-rc.1".parse()?)?;
    assert!(matches!(app.check(Asked::ByPerson)?, State::Newest { .. }));
    world.offer_as("0.3.0", package(world.path(), "0.3.0")?)?;
    let offer = offered(app.check(Asked::ByPerson)?)?;
    assert_eq!(offer.version.to_string(), "0.3.0");
    app.updates.download();
    assert!(matches!(app.rest()?, State::Ready(_)));
    if cfg!(not(windows)) {
        let next = app.updates.put_in_place(Next::End);
        assert_eq!(next.map_err(|problem| problem.whole())?, None);
        assert_eq!(world.installed()?, "0.3.0");
    }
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
    world.publish(&[world.release("0.2.0", "New", None)]);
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
fn our_key_is_ed25519() -> Answer {
    let keys = Keys::of_packages();
    PublicKey::from_base64(&keys.key)?;
    // The two letters stand for "Ed", the first bytes of a key of this kind.
    assert!(keys.key.starts_with("RW"), "{}", keys.key);
    assert_eq!(keys.other, None);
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
