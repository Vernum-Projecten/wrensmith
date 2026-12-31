// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A version that is ready while the app runs on, or ends without installing it.

use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};

use serde_json::json;
use wrensmith_update::{Asked, Fits, Next, State, Step, Version};

use crate::package;
use crate::server::File;
use crate::support::{Answer, App, NEW, OLD, PACKAGE, World, failed, offered};

const NEWEST: Version = Version::new(0, 3, 0);

/// Has version 0.2.0 ready.
fn ready(world: &World) -> Result<App, Box<dyn Error>> {
    let app = world.start(OLD)?;
    let state = app.fetch()?;
    is_ready(&state, &NEW)?;
    Ok(app)
}

fn is_ready(state: &State, version: &Version) -> Answer {
    match state {
        State::Ready(offer) if offer.version == *version => Ok(()),
        other => Err(format!("{version} is not ready: {other:?}").into()),
    }
}

/// Lets the server name version 0.3.0.
fn offer_the_newest(world: &World) -> Answer {
    let package = package::package(world.path(), "0.3.0")?;
    world.offer_as("0.3.0", package, &json!({"version": "0.3.0"}))
}

fn file(world: &World) -> PathBuf {
    let name = format!("eu-wrensmith-update-package.{}", package::FORMAT);
    world.folders().cache().join("update").join(name)
}

/// Ends the app. The installer of Windows has tests of its own, in `installing`.
fn end(world: &World, app: &App, wanted: &str) -> Answer {
    if cfg!(windows) && wanted != "0.1.0" {
        return Ok(());
    }
    let next = app.updates.put_in_place(Next::End);
    assert_eq!(next.map_err(|problem| problem.whole())?, None);
    assert_eq!(world.installed()?, wanted);
    assert_eq!(world.beside()?, Vec::<String>::new());
    Ok(())
}

#[test]
fn it_is_ready_after_the_next_start_without_a_download() -> Answer {
    let world = World::new()?;
    drop(ready(&world)?);
    let app = world.start(OLD)?;
    assert!(app.updates.state().is_busy() || matches!(app.updates.state(), State::Ready(_)));
    // It can have been taken back since then.
    assert!(app.updates.is_due(SystemTime::now()));
    let (state, _) = app.until(|state| matches!(state, State::Ready(_)))?;
    is_ready(&state, &NEW)?;
    assert_eq!(state.offer().ok_or("no offer")?.changes.len(), 2);
    assert_eq!(world.server.asked_for("versions.json"), 1);
    is_ready(&app.check(Asked::ByApp)?, &NEW)?;
    assert!(!app.updates.is_due(SystemTime::now()));
    assert_eq!(world.server.asked_for("versions.json"), 2);
    assert_eq!(world.server.asked_for(PACKAGE), 1);
    end(&world, &app, "0.2.0")
}

/// The app asks at once, and then the version is not ready again yet.
#[test]
fn a_question_right_after_the_start_is_not_lost() -> Answer {
    let world = World::new()?;
    drop(ready(&world)?);
    offer_the_newest(&world)?;
    let app = world.start(OLD)?;
    app.updates.check(Asked::ByApp, SystemTime::now());
    let (state, _) = app.until(|state| matches!(state, State::Offered(_)))?;
    assert_eq!(offered(state)?.version, NEWEST);
    end(&world, &app, "0.1.0")
}

#[test]
fn a_newer_version_takes_the_place_of_the_one_that_is_ready() -> Answer {
    let world = World::new()?;
    let app = ready(&world)?;
    offer_the_newest(&world)?;
    assert_eq!(offered(app.check(Asked::ByPerson)?)?.version, NEWEST);
    // The state comes before the old package goes.
    app.updates.download();
    is_ready(&app.rest()?, &NEWEST)?;
    drop(app);
    let app = world.start(OLD)?;
    is_ready(&app.rest()?, &NEWEST)?;
    end(&world, &app, "0.3.0")
}

/// The server names the version before it again, or one that the app has already.
#[test]
fn a_version_that_was_taken_back_is_not_installed() -> Answer {
    for before in ["0.1.5", "0.1.0"] {
        let world = World::new()?;
        let app = ready(&world)?;
        let package = package::package(world.path(), before)?;
        world.offer_as(before, package, &json!({ "version": before }))?;
        let state = app.check(Asked::ByApp)?;
        assert!(
            !matches!(state, State::Ready(_)) && state.offer().is_none_or(|new| new.version != NEW),
            "{state:?}"
        );
        end(&world, &app, "0.1.0")?;
        drop(app);
        let app = world.start(OLD)?;
        assert!(matches!(app.updates.state(), State::Unknown));
        assert!(!file(&world).exists());
    }
    Ok(())
}

/// Somebody published other bytes under the same number.
#[test]
fn the_same_version_with_another_package_is_another_one() -> Answer {
    let world = World::new()?;
    let app = ready(&world)?;
    world.offer(b"other".to_vec(), &json!({}))?;
    assert_eq!(offered(app.check(Asked::ByApp)?)?.version, NEW);
    end(&world, &app, "0.1.0")
}

#[test]
fn without_an_answer_the_version_still_takes_its_place() -> Answer {
    for asked in [Asked::ByApp, Asked::ByPerson] {
        let world = World::new()?;
        let app = ready(&world)?;
        world.server.remove("versions.json");
        let state = app.check(asked)?;
        if asked == Asked::ByApp {
            is_ready(&state, &NEW)?;
        } else {
            assert_eq!(failed(state)?.0, Step::Check);
        }
        end(&world, &app, "0.2.0")?;
    }
    // Who tries again after the error needs no server.
    let world = World::new()?;
    let app = ready(&world)?;
    world.server.remove("versions.json");
    world.server.remove(PACKAGE);
    failed(app.check(Asked::ByPerson)?)?;
    app.updates.download();
    is_ready(&app.rest()?, &NEW)?;
    end(&world, &app, "0.2.0")
}

#[test]
fn an_end_while_the_app_asks_installs_it_and_the_answer_is_too_late() -> Answer {
    let world = World::new()?;
    let app = ready(&world)?;
    let (held, gate) = File::held(b"{}".to_vec());
    world.server.serve("versions.json", held);
    // Its answer would be an error that a person sees.
    app.updates.check(Asked::ByPerson, SystemTime::now());
    app.until(|state| matches!(state, State::Checking { .. }))?;
    if cfg!(windows) {
        return Ok(());
    }
    end(&world, &app, "0.2.0")?;
    drop(gate);
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(1) {
        is_ready(&app.updates.state(), &NEW)?;
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// Also after a check without an answer, when it is on offer with an error.
#[test]
fn a_ready_version_that_a_person_skips_is_not_installed() -> Answer {
    for with_an_error in [false, true] {
        let world = World::new()?;
        let app = ready(&world)?;
        if with_an_error {
            world.server.remove("versions.json");
            failed(app.check(Asked::ByPerson)?)?;
        }
        app.updates.skip();
        assert!(matches!(app.updates.state(), State::Declined(offer) if offer.version == NEW));
        let next = app.updates.put_in_place(Next::End);
        assert_eq!(next.map_err(|problem| problem.whole())?, None);
        assert_eq!(world.installed()?, "0.1.0");
        drop(app);
        assert!(matches!(world.start(OLD)?.updates.state(), State::Unknown));
    }
    Ok(())
}

/// The app can end before the package is gone, so what the person said counts too.
#[test]
fn a_skipped_version_is_not_ready_after_the_next_start() -> Answer {
    let world = World::new()?;
    drop(ready(&world)?);
    let memory = world.folders().data().join("updates.json");
    let mut said: serde_json::Value = serde_json::from_slice(&fs::read(&memory)?)?;
    said["skipped"] = "0.2.0".into();
    fs::write(&memory, said.to_string())?;
    assert!(matches!(world.start(OLD)?.updates.state(), State::Unknown));
    assert!(!file(&world).exists());
    Ok(())
}

#[test]
fn a_ready_version_for_later_is_quiet_and_still_installed() -> Answer {
    let world = World::new()?;
    let app = ready(&world)?;
    let now = SystemTime::now();
    let hours = |hours| now + Duration::from_hours(hours);
    app.updates.remind_later(now);
    assert!(matches!(app.updates.state(), State::Declined(offer) if offer.version == NEW));
    app.until(|state| matches!(state, State::Declined(_)))?;
    app.updates.check(Asked::ByApp, hours(23));
    assert!(matches!(app.rest()?, State::Declined(_)));
    app.updates.check(Asked::ByApp, hours(24));
    is_ready(&app.rest()?, &NEW)?;
    app.updates.remind_later(now);
    app.until(|state| matches!(state, State::Declined(_)))?;
    // It is as quiet after the next start.
    drop(app);
    let app = world.start(OLD)?;
    assert!(matches!(app.rest()?, State::Declined(offer) if offer.version == NEW));
    is_ready(&app.check(Asked::ByPerson)?, &NEW)?;
    app.updates.remind_later(now);
    end(&world, &app, "0.2.0")
}

/// A newer version that needs a newer system does not take the ready one away.
#[test]
fn a_version_that_cannot_run_here_stands_beside_the_one_that_is_ready() -> Answer {
    let asset = |world: &World| {
        json!({
            "url": format!("{}/{PACKAGE}", world.server.address),
            "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "format": package::FORMAT, "size": 7, "signature": "none", "sha256": "0".repeat(64),
            "minimum_os_version": "99999.0",
        })
    };
    let world = World::new()?;
    let app = ready(&world)?;
    let both = json!({"version": "0.3.0", "notes": "# 0.3.0\nNewer\n# 0.2.0\nNew\n"});
    world.publish(&asset(&world), &both)?;
    let state = app.check(Asked::ByPerson)?;
    is_ready(&state, &NEW)?;
    let newer = state.offer().and_then(|offer| offer.newer.clone());
    let newer = newer.ok_or("nobody hears of the newer one")?;
    assert_eq!(newer.version, NEWEST);
    assert!(matches!(newer.fits, Fits::Needs { .. }), "{newer:?}");
    // It is the same the next time, and after the next start.
    is_ready(&app.check(Asked::ByApp)?, &NEW)?;
    drop(app);
    let app = world.start(OLD)?;
    is_ready(&app.rest()?, &NEW)?;
    end(&world, &app, "0.2.0")?;

    // The text of the newer one no longer names the ready one, so that was taken back.
    let world = World::new()?;
    let app = ready(&world)?;
    let alone = json!({"version": "0.3.0", "notes": "# 0.3.0\nNewer\n# 0.1.0\nFirst\n"});
    world.publish(&asset(&world), &alone)?;
    let offer = offered(app.check(Asked::ByPerson)?)?;
    assert_eq!((&offer.version, &offer.newer), (&NEWEST, &None));
    end(&world, &app, "0.1.0")
}

/// A signed file is an answer, also when nothing in it is for this computer.
#[test]
fn a_version_that_was_taken_back_goes_without_a_package_for_this_computer() -> Answer {
    let other = json!({"url": "https://a", "os": "other", "arch": "other"});
    let without_a_hash = json!({
        "url": "https://a", "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
        "format": package::FORMAT,
    });
    let gone = json!({"version": "0.3.0", "notes": "# 0.3.0\nNewer\n"});
    let same = json!({});
    let old = json!({"version": "0.1.5"});
    for (asked, asset, file_says) in [
        (Asked::ByPerson, &other, &gone),
        (Asked::ByApp, &other, &gone),
        (Asked::ByPerson, &without_a_hash, &gone),
        (Asked::ByPerson, &other, &same),
        (Asked::ByPerson, &other, &old),
    ] {
        let world = World::new()?;
        let app = ready(&world)?;
        world.publish(asset, file_says)?;
        let state = app.check(asked)?;
        let is_older = file_says == &old && !matches!(state, State::Ready(_));
        assert!(
            is_older
                || matches!((asked, &state), (Asked::ByApp, State::Unknown))
                || matches!(
                    &state,
                    State::Failed {
                        step: Step::Check,
                        offer: None,
                        ..
                    }
                ),
            "{asked:?} {asset} {file_says}: {state:?}"
        );
        assert!(!file(&world).exists(), "{asset} {file_says}");
        end(&world, &app, "0.1.0")?;
        drop(app);
        assert!(matches!(world.start(OLD)?.updates.state(), State::Unknown));
    }
    Ok(())
}

/// It is still named, and only the newer one is not for this computer.
#[test]
fn a_ready_version_stays_when_the_newer_one_has_no_download_here() -> Answer {
    let other = json!({"url": "https://a", "os": "other", "arch": "other"});
    let world = World::new()?;
    let app = ready(&world)?;
    let both = json!({"version": "0.3.0", "notes": "# 0.3.0\nNewer\n# 0.2.0\nNew\n"});
    world.publish(&other, &both)?;
    let state = app.check(Asked::ByPerson)?;
    is_ready(&state, &NEW)?;
    let newer = state.offer().and_then(|offer| offer.newer.clone());
    let newer = newer.ok_or("nobody hears of the newer one")?;
    assert_eq!((&newer.version, &newer.fits), (&NEWEST, &Fits::NoDownload));
    end(&world, &app, "0.2.0")
}

/// A file about versions counts for 30 days, so the newest one is kept.
#[test]
fn a_new_file_about_the_same_version_is_kept_for_the_next_start() -> Answer {
    let world = World::new()?;
    let app = ready(&world)?;
    let kept =
        || fs::read_to_string(file(&world).with_file_name("eu-wrensmith-update-versions.json"));
    assert!(!kept()?.contains("a new word"));
    let package = fs::read(file(&world))?;
    world.offer(package, &json!({"notes": "# 0.2.0\na new word\n"}))?;
    is_ready(&app.check(Asked::ByApp)?, &NEW)?;
    assert!(kept()?.contains("a new word"));
    Ok(())
}

/// "Later" counts for a day, and a person can change their mind before that.
#[test]
fn a_version_that_a_person_wanted_after_all_is_ready_after_the_next_start() -> Answer {
    let world = World::new()?;
    let app = world.start(OLD)?;
    app.check(Asked::ByPerson)?;
    app.updates.remind_later(SystemTime::now());
    app.updates.download();
    app.until(|state| matches!(state, State::Ready(_)))?;
    drop(app);
    is_ready(&world.start(OLD)?.rest()?, &NEW)
}

/// The app was updated in another way, such as with the package of a person.
#[test]
fn a_package_that_is_not_newer_than_the_app_goes_away() -> Answer {
    for runs in [NEW, NEWEST] {
        let world = World::new()?;
        drop(ready(&world)?);
        assert!(file(&world).exists());
        let app = world.start(runs)?;
        assert!(matches!(app.updates.state(), State::Unknown));
        assert!(!file(&world).exists());
    }
    Ok(())
}

/// Nobody hears of a version that cannot be ready any more.
#[test]
fn a_version_that_somebody_changed_is_forgotten() -> Answer {
    let world = World::new()?;
    drop(ready(&world)?);
    // On macOS this changes only the time in the head of the archive. So the app in it is a good one, and only its
    // hash and its signature say no.
    let mut other = fs::read(file(&world))?;
    *other.get_mut(5).ok_or("no package")? ^= 1;
    fs::remove_dir_all(world.folders().cache())?;
    let cases: [(&str, &dyn Fn() -> std::io::Result<()>); 3] = [
        ("no package", &|| fs::write(file(&world), "changed")),
        ("another one", &|| fs::write(file(&world), &other)),
        ("no file about versions", &|| {
            fs::write(
                file(&world).with_file_name("eu-wrensmith-update-versions.json"),
                "{}",
            )
        }),
    ];
    for (what, change) in cases {
        drop(ready(&world)?);
        change()?;
        let app = world.start(OLD)?;
        let mut state = app.updates.state();
        if state.is_busy() {
            state = app.rest()?;
        }
        assert!(matches!(state, State::Unknown), "{what}: {state:?}");
        assert!(!file(&world).exists(), "{what}");
        end(&world, &app, "0.1.0")?;
        assert!(matches!(world.start(OLD)?.updates.state(), State::Unknown));
    }
    Ok(())
}

/// After a version from an earlier start did not take its place, the same app can try it again.
#[cfg(unix)]
#[test]
fn a_version_that_did_not_take_its_place_can_be_tried_again() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;

    use wrensmith_update::Problem;

    let world = World::new()?;
    drop(ready(&world)?);
    let app = world.start(OLD)?;
    is_ready(&app.rest()?, &NEW)?;
    let folder = world.app.parent().ok_or("no folder")?;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o555))?;
    let refused = app.updates.put_in_place(Next::End);
    fs::set_permissions(folder, fs::Permissions::from_mode(0o755))?;
    assert!(matches!(refused, Err(problem) if matches!(*problem, Problem::NotAllowed(_))));
    assert_eq!(failed(app.rest()?)?.0, Step::PutInPlace);
    app.updates.download();
    is_ready(&app.rest()?, &NEW)?;
    assert_eq!(world.server.asked_for(PACKAGE), 1);
    let next = app.updates.put_in_place(Next::End);
    assert_eq!(next.map_err(|problem| problem.whole())?, None);
    // The folder of the first try stays until the next start, because nobody could remove it.
    assert_eq!(world.installed()?, "0.2.0");
    Ok(())
}
