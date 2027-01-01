// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The last step on macOS and Linux. Windows has an installer for it, and `installing` goes through that.

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt as _;
use std::time::SystemTime;

use wrensmith_update::{Asked, Next, Problem, State, Step, Version};

use crate::support::{Answer, NEW, OLD, PACKAGE, World, failed};

#[test]
fn a_new_version_takes_its_place_at_the_end() -> Answer {
    let world = World::new()?;
    let app = world.start(OLD)?;
    assert_eq!(app.update(Next::End)?, None);
    assert_eq!(world.installed()?, "0.2.0");
    #[cfg(target_os = "macos")]
    assert!(crate::package::macos::has_all(&world.app)?);
    assert_eq!(world.beside()?, Vec::<String>::new());
    drop(app);
    let app = world.start(NEW)?;
    assert!(matches!(app.updates.state(), State::Unknown));
    let left = std::fs::read_dir(world.folders().cache().join("update"))?;
    assert_eq!(left.count(), 0);
    assert!(matches!(app.check(Asked::ByPerson)?, State::Newest { .. }));
    Ok(())
}

/// A person can keep the app elsewhere. The link stays, and the app behind it is the new one.
#[test]
fn an_app_behind_a_link_is_replaced_where_it_is() -> Answer {
    let world = World::new()?;
    let elsewhere = world.path().join("elsewhere");
    fs::create_dir_all(&elsewhere)?;
    let real = elsewhere.join(world.app.file_name().ok_or("no name")?);
    fs::rename(&world.app, &real)?;
    std::os::unix::fs::symlink(&real, &world.app)?;
    assert_eq!(world.start(OLD)?.update(Next::End)?, None);
    assert!(world.app.is_symlink());
    assert_eq!(world.installed()?, "0.2.0");
    assert_eq!(fs::read_dir(&elsewhere)?.count(), 1);
    Ok(())
}

#[test]
fn the_new_version_can_start_after_the_old_one() -> Answer {
    let world = World::new()?;
    let started = world.start(OLD)?.update(Next::StartAgain)?;
    assert_eq!(started, Some(world.app.canonicalize()?));
    assert_eq!(world.installed()?, "0.2.0");
    Ok(())
}

/// Whoever keeps an `AppImage` for themselves alone keeps the new one so too, and can start it.
#[cfg(not(target_os = "macos"))]
#[test]
fn the_new_version_has_the_rights_of_the_old_one() -> Answer {
    for (old, new) in [
        (0o700, 0o700),
        (0o755, 0o755),
        (0o775, 0o775),
        (0o600, 0o700),
        (0o777, 0o775),
        // It would start as another user.
        (0o4755, 0o755),
    ] {
        let world = World::new()?;
        fs::set_permissions(&world.app, Permissions::from_mode(old))?;
        assert_eq!(world.start(OLD)?.update(Next::End)?, None);
        assert_eq!(world.installed()?, "0.2.0");
        let rights = fs::metadata(&world.app)?.permissions().mode() & 0o7777;
        assert_eq!(rights, new, "{rights:o} after {old:o}");
    }
    Ok(())
}

#[test]
fn an_app_that_was_removed_does_not_come_back() -> Answer {
    let world = World::new()?;
    let app = world.start(OLD)?;
    let state = app.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    let gone = world.path().join("trash");
    fs::rename(&world.app, &gone)?;
    let ended = app.updates.put_in_place(Next::End);
    assert!(matches!(ended, Err(problem) if matches!(*problem, Problem::Replaced)));
    assert!(matches!(app.updates.state(), State::Unknown));
    assert!(!world.app.exists());
    assert_eq!(world.beside()?, Vec::<String>::new());
    Ok(())
}

/// A person puts another app there while the old one still runs, also an older one after a bad version.
#[test]
fn an_app_that_was_replaced_meanwhile_stays() -> Answer {
    for (put, runs) in [
        ("0.3.0", Version::new(0, 3, 0)),
        ("0.0.9", Version::new(0, 0, 9)),
    ] {
        for next in [Next::End, Next::StartAgain] {
            let world = World::new()?;
            let app = world.start(OLD)?;
            let state = app.fetch()?;
            assert!(matches!(state, State::Ready(_)), "{state:?}");
            let by_hand = world.path().join("by hand");
            fs::create_dir_all(&by_hand)?;
            let other = crate::package::app(&by_hand, put)?;
            fs::rename(&world.app, world.path().join("trash"))?;
            fs::rename(other, &world.app)?;
            let ended = app.updates.put_in_place(next);
            assert!(
                matches!(&ended, Err(problem) if matches!(**problem, Problem::Replaced)),
                "{ended:?}"
            );
            assert_eq!(world.installed()?, put);
            assert_eq!(world.beside()?, Vec::<String>::new());
            // Nobody hears of it, now or after the next start, and nothing is ready any more.
            assert!(matches!(app.updates.state(), State::Unknown));
            drop(app);
            let app = world.start(runs.clone())?;
            assert!(matches!(app.updates.state(), State::Unknown));
            assert!(app.updates.is_due(SystemTime::now()));
            assert_eq!(app.updates.put_in_place(Next::End).ok(), Some(None));
            assert_eq!(world.installed()?, put);
        }
    }
    Ok(())
}

#[test]
fn a_folder_that_cannot_be_written_is_known_before_the_download() -> Answer {
    let world = World::new()?;
    let folder = world.app.parent().ok_or("no folder")?;
    // Somebody changes it while the app runs.
    let app = world.start(OLD)?;
    fs::set_permissions(folder, Permissions::from_mode(0o555))?;
    let state = app.fetch();
    fs::set_permissions(folder, Permissions::from_mode(0o755))?;
    let (step, problem) = failed(state?)?;
    assert_eq!(step, Step::Download);
    assert!(matches!(*problem, Problem::NotAllowed(_)), "{problem:?}");
    assert_eq!(world.server.asked_for(PACKAGE), 0);
    assert_eq!(world.installed()?, "0.1.0");
    Ok(())
}

/// The app ends all the same, so only the next start can tell it.
#[test]
fn a_version_that_cannot_take_its_place_is_told_after_the_next_start() -> Answer {
    let world = World::new()?;
    let app = world.start(OLD)?;
    let state = app.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    assert_eq!(app.updates.installed(), Some(&*world.app.canonicalize()?));
    let folder = world.app.parent().ok_or("no folder")?;
    fs::set_permissions(folder, Permissions::from_mode(0o555))?;
    let refused = app.updates.put_in_place(Next::StartAgain);
    fs::set_permissions(folder, Permissions::from_mode(0o755))?;
    assert!(matches!(refused, Err(problem) if matches!(*problem, Problem::NotAllowed(_))));
    drop(app);
    let app = world.start(OLD)?;
    let (step, problem) = failed(app.updates.state())?;
    assert_eq!(step, Step::PutInPlace);
    assert!(matches!(&*problem, Problem::NotInPlace(version) if *version == NEW));
    assert_eq!(world.installed()?, "0.1.0");
    // A person tries it again.
    drop(app);
    assert_eq!(world.start(OLD)?.update(Next::End)?, None);
    assert_eq!(world.installed()?, "0.2.0");
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn a_damaged_package_that_we_signed_changes_nothing() -> Answer {
    use crate::package::{self, macos};
    use serde_json::json;

    let world = World::empty()?;
    let app = world.start(OLD)?;
    // No archive at all, and one that ends too early.
    let mut half = package::package(world.path(), "0.2.0")?;
    half.truncate(half.len().div_ceil(2));
    for damaged in [vec![7; 100_000], half] {
        world.offer(damaged, &json!({}))?;
        let (step, problem) = failed(app.fetch()?)?;
        assert_eq!(step, Step::Prepare);
        assert!(matches!(*problem, Problem::NotWhole(_)), "{problem:?}");
    }
    // An app whose seal is broken.
    let work = tempfile::tempdir()?;
    let broken = package::app(work.path(), "0.2.0")?;
    fs::write(broken.join("Contents/Resources/heart"), "0.2.0\nshort")?;
    world.offer(macos::archive(work.path())?, &json!({}))?;
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Prepare);
    assert!(matches!(*problem, Problem::NotWhole(_)), "{problem:?}");
    // An old app that somebody signed as the new one.
    world.offer(package::package(world.path(), "0.1.5")?, &json!({}))?;
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Prepare);
    assert!(matches!(*problem, Problem::NotTrusted(_)), "{problem:?}");
    // Two apps in one package.
    let work = tempfile::tempdir()?;
    let one = package::app(work.path(), "0.2.0")?;
    fs::rename(&one, work.path().join("Other.app"))?;
    package::app(work.path(), "0.2.0")?;
    world.offer(macos::archive(work.path())?, &json!({}))?;
    failed(app.fetch()?)?;
    assert_eq!(world.installed()?, "0.1.0");
    assert_eq!(world.beside()?, Vec::<String>::new());
    Ok(())
}

/// A key for packages that somebody stole is not enough on macOS, also when the installed app has no team.
#[cfg(target_os = "macos")]
#[test]
fn a_new_version_without_our_team_is_refused() -> Answer {
    use crate::support::{App, setup};

    let world = World::new()?;
    let mut setup = setup(OLD, world.source(), world.folders(), world.app.clone())?;
    setup.team = Some(wrensmith_update::TEAM.to_owned());
    let app = App::open(setup);
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Prepare);
    assert!(matches!(*problem, Problem::NotTrusted(_)), "{problem:?}");
    assert_eq!(world.installed()?, "0.1.0");
    assert_eq!(world.beside()?, Vec::<String>::new());
    Ok(())
}

/// Only Apple makes a certificate and a ticket, so this takes an app of version 0.2.0 that has both.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "WRENSMITH_NOTARIZED_APP has to name an app of version 0.2.0 that Apple looked at"]
fn only_our_team_and_apple_together_are_trusted() -> Answer {
    use crate::package::{self, macos};
    use serde_json::json;

    let real = std::env::var("WRENSMITH_NOTARIZED_APP")?;
    let mut world = World::empty()?;
    world.app = world.app.with_file_name("Real.app");
    let installed = world.app.display().to_string();
    macos::tool("ditto", &[&real, &installed])?;
    let app = world.start(OLD)?;

    // A good seal and the right version, and Apple knows nobody behind it.
    world.offer(package::package(world.path(), "0.2.0")?, &json!({}))?;
    let (step, problem) = failed(app.fetch()?)?;
    assert_eq!(step, Step::Prepare);
    assert!(matches!(*problem, Problem::NotTrusted(_)), "{problem:?}");

    let work = tempfile::tempdir()?;
    let packed = work.path().join("Wrensmith.app").display().to_string();
    macos::tool("ditto", &[&real, &packed])?;
    world.offer(macos::archive(work.path())?, &json!({}))?;
    assert_eq!(app.update(Next::End)?, None);
    macos::tool("diff", &["-r", "--no-dereference", &real, &installed])?;
    macos::tool("xcrun", &["stapler", "validate", "-q", &installed])?;
    macos::tool("spctl", &["--assess", "--type", "execute", &installed])
}
