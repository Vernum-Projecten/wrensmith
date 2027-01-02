// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app that ends in the middle of an update, as in a crash or a power cut.

#[cfg(unix)]
use std::error::Error;
#[cfg(unix)]
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, SystemTime};

use wrensmith_update::{Asked, Next, Problem, State, Step};

use crate::support::{Answer, App, NEW, OLD, World, failed};

const AT: &str = "WRENSMITH_TEST_AT";
const WORLD: &str = "WRENSMITH_TEST_WORLD";

/// The code of a program that came to the end.
const WHOLE: i32 = 41;
/// The code of one that ended in the middle. A test that fails has 101.
const STOPPED: i32 = 42;

/// Updates the app, and ends this program at once at a step. The other tests start it, and otherwise it
/// does nothing.
#[test]
fn an_app_that_ends_in_the_middle() -> Answer {
    let (Ok(at), Ok(world)) = (std::env::var(AT), std::env::var(WORLD)) else {
        return Ok(());
    };
    let app = App::described(&world)?;
    let (step, wait) = at.split_once(' ').ok_or("no step")?;
    let wait = Duration::from_micros(wait.parse()?);
    let end_at = |now: &str| {
        if now == step {
            thread::spawn(move || {
                thread::sleep(wait);
                #[expect(
                    clippy::exit,
                    reason = "nothing may be cleaned up, and an abort leaves a report on macOS"
                )]
                std::process::exit(STOPPED);
            });
        }
    };
    end_at("checking");
    app.updates.check(Asked::ByPerson, SystemTime::now());
    app.rest()?;
    end_at("downloading");
    app.updates.download();
    app.until(|state| matches!(state, State::Preparing(_)))?;
    end_at("preparing");
    app.until(|state| matches!(state, State::Ready(_)))?;
    if cfg!(unix) {
        end_at("placing");
        app.updates.put_in_place(Next::End)?;
    }
    #[expect(clippy::exit, reason = "the test that started this waits for the code")]
    std::process::exit(WHOLE);
}

/// Updates in a program that ends at this step. Says whether it came to the end after all.
#[expect(
    clippy::disallowed_types,
    reason = "the test ends a program of its own"
)]
fn update_and_end(world: &World, at: &str) -> Result<bool, Box<dyn std::error::Error>> {
    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "stopped::an_app_that_ends_in_the_middle",
            "--nocapture",
        ])
        .env(AT, at)
        .env(WORLD, world.description())
        .output()?;
    match output.status.code() {
        Some(WHOLE) => Ok(true),
        Some(STOPPED) => Ok(false),
        _ => Err(format!("{at}: {output:?}").into()),
    }
}

/// The app is whole after every end, and the next start updates as if nothing had happened.
fn goes_on_after(steps: &[(&str, &[u64])]) -> Answer {
    goes_on_in(&World::new()?, steps)
}

fn goes_on_in(world: &World, steps: &[(&str, &[u64])]) -> Answer {
    let mut ended = 0;
    for (step, waits) in steps {
        for wait in *waits {
            let at = format!("{step} {wait}");
            ended += usize::from(!update_and_end(world, &at)?);
            if !world.app.exists() {
                // Only a disk that cannot swap has this moment.
                drop(world.start(OLD)?);
            }
            let present = world
                .installed()
                .map_err(|error| format!("{at}: {error}"))?;
            if present == "0.2.0" {
                let app = world.start(NEW)?;
                assert!(matches!(app.updates.state(), State::Unknown), "{at}");
                assert_eq!(world.beside()?, Vec::<String>::new(), "{at}");
                // Back to the beginning for the next round.
                if world.app.is_dir() {
                    std::fs::remove_dir_all(&world.app)?;
                } else {
                    std::fs::remove_file(&world.app)?;
                }
                let folder = world.app.parent().ok_or("no folder")?;
                crate::package::app(folder, "0.1.0")?;
                continue;
            }
            assert_eq!(present, "0.1.0", "{at}");
            let app = world.start(OLD)?;
            let mut state = app.updates.state();
            if state.is_busy() {
                // It was ready, so it becomes that again.
                state = app.rest()?;
            } else if !matches!(state, State::Ready(_)) {
                assert_eq!(world.beside()?, Vec::<String>::new(), "{at}");
            }
            if !matches!(state, State::Ready(_)) {
                state = app.fetch()?;
            }
            assert!(matches!(state, State::Ready(_)), "{at}: {state:?}");
            // The next round begins without a version that is ready.
            std::fs::remove_dir_all(world.folders().cache().join("update"))?;
        }
    }
    assert!(ended > 0, "no program ended in the middle");
    Ok(())
}

#[test]
fn an_end_while_it_asks_or_downloads_changes_nothing() -> Answer {
    goes_on_after(&[
        ("checking", &[0, 2_000]),
        ("downloading", &[0, 3_000, 15_000, 60_000]),
    ])
}

/// The new version runs while it is tried, and nobody would see it when the app is gone. That each program of the app
/// ends with it has its test in `wrensmith_process`, on Windows too.
#[cfg(unix)]
#[expect(
    clippy::disallowed_types,
    reason = "the test ends a program of its own"
)]
#[test]
fn a_version_that_is_tried_ends_with_the_app() -> Answer {
    const LONG: Duration = Duration::from_mins(1);
    let world = crate::trying::world()?;
    let file = world.path().join("held");
    let is_held = || {
        let found = std::fs::File::open(&file).map(|file| file.try_lock());
        matches!(found, Ok(Err(std::fs::TryLockError::WouldBlock)))
    };
    let wait_until = |wanted: bool| {
        let begin = std::time::Instant::now();
        while is_held() != wanted && begin.elapsed() < LONG {
            thread::sleep(Duration::from_millis(20));
        }
        is_held() == wanted
    };
    let mut app = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "stopped::an_app_that_ends_in_the_middle"])
        .env(AT, "nowhere 0")
        .env(WORLD, world.description())
        .env("WRENSMITH_TRIAL", "240")
        .env("WRENSMITH_TEST_WISH", "hang")
        .env("WRENSMITH_TEST_HELD", &file)
        .stdout(std::process::Stdio::null())
        .spawn()?;
    let is_tried = wait_until(true);
    app.kill()?;
    app.wait()?;
    assert!(is_tried, "the new version never ran");
    assert!(wait_until(false), "it still runs");
    assert_eq!(world.installed()?, "0.1.0");
    let app = world.start(OLD)?;
    assert!(matches!(app.updates.state(), State::Unknown));
    assert_eq!(world.beside()?, Vec::<String>::new());
    Ok(())
}

/// On Windows there is no copy to prepare, so it takes no time in which the app can end.
#[cfg(unix)]
#[test]
fn an_end_while_it_prepares_changes_nothing() -> Answer {
    goes_on_after(&[("preparing", &[0, 30_000, 120_000, 400_000, 900_000])])
}

#[cfg(unix)]
#[test]
fn an_end_while_it_takes_its_place_leaves_one_whole_app() -> Answer {
    goes_on_after(&[("placing", &[0, 50, 200, 500, 1_000, 2_000, 5_000])])
}

/// These disks have no swap, so the old app moves away before the new one comes. Each has a test of its own, because
/// they write slowly and can run beside each other.
#[cfg(target_os = "macos")]
mod without_the_swap {
    use wrensmith_test_disks::Kind;

    use super::{Answer, World, goes_on_in};
    use crate::disk::Disk;

    fn an_end_loses_no_app(kind: Kind) -> Answer {
        let disk = Disk::make(kind)?;
        let mut world = World::new()?;
        let place = disk.place.join("Applications");
        std::fs::create_dir_all(&place)?;
        world.app = crate::package::app(&place, "0.1.0")?;
        goes_on_in(&world, &[("placing", &[500, 5_000])])
    }

    #[test]
    fn an_end_on_fat_loses_no_app() -> Answer {
        an_end_loses_no_app(Kind::Fat)
    }

    #[test]
    fn an_end_on_exfat_loses_no_app() -> Answer {
        an_end_loses_no_app(Kind::ExFat)
    }

    #[test]
    fn an_end_on_hfs_loses_no_app() -> Answer {
        an_end_loses_no_app(Kind::Hfs)
    }
}

/// Makes a folder beside the app, as an update of a user has one.
#[cfg(unix)]
fn beside(world: &World, user: u32, end: &str, rights: u32) -> Result<PathBuf, Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut name = std::ffi::OsString::from(".");
    name.push(world.app.file_name().ok_or("no name")?);
    name.push(format!(".update-{user}-{end}"));
    let folder = world.app.with_file_name(name);
    std::fs::create_dir_all(&folder)?;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(rights))?;
    Ok(folder)
}

/// The moment between the two moves is too short to hit each time, so this makes what it leaves.
#[cfg(unix)]
#[test]
fn an_app_that_had_moved_away_comes_back() -> Answer {
    let world = World::new()?;
    let folder = beside(&world, rustix::process::getuid().as_raw(), "aB3dE9", 0o700)?;
    std::fs::rename(&world.app, folder.join("old"))?;
    // Finder leaves it where a person looked.
    std::fs::write(folder.join(".DS_Store"), "")?;
    let app = world.start(OLD)?;
    assert_eq!(world.installed()?, "0.1.0");
    assert_eq!(world.beside()?, Vec::<String>::new());
    let state = app.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    Ok(())
}

/// Others can write beside an app that a whole group may change. Nothing of theirs becomes the app or goes away.
#[cfg(unix)]
#[test]
fn a_folder_beside_the_app_that_is_not_ours_is_left_alone() -> Answer {
    let world = World::new()?;
    let me = rustix::process::getuid().as_raw();
    let mut theirs = Vec::new();
    for (user, end, rights) in [
        (me, "holiday", 0o700),
        (me, "aB3dE9", 0o700),
        (me + 1, "aB3dE9", 0o700),
    ] {
        theirs.push(beside(&world, user, end, rights)?);
    }
    // A folder of the person with another name, that somebody gave ours.
    let beach = theirs.get(1).ok_or("no folder")?.join("beach");
    std::fs::write(&beach, "sand")?;
    let holiday = world.path().join("holiday");
    std::fs::create_dir_all(&holiday)?;
    theirs.push(holiday.clone());
    for folder in &theirs {
        std::fs::write(folder.join("old"), "theirs")?;
    }
    let link = beside(&world, me, "aaaaaa", 0o700)?;
    std::fs::remove_dir(&link)?;
    std::os::unix::fs::symlink(&holiday, &link)?;
    let away = world.path().join("away");
    std::fs::rename(&world.app, &away)?;
    drop(world.start(OLD)?);
    assert!(!world.app.exists(), "something of others became the app");
    std::fs::rename(&away, &world.app)?;
    let app = world.start(OLD)?;
    assert!(matches!(app.fetch()?, State::Ready(_)));
    app.updates.put_in_place(Next::End)?;
    assert_eq!(world.installed()?, "0.2.0");
    for folder in &theirs {
        assert_eq!(
            std::fs::read(folder.join("old"))?,
            b"theirs",
            "{}",
            folder.display()
        );
    }
    assert_eq!(std::fs::read(beach)?, b"sand");
    assert!(link.is_symlink());
    Ok(())
}

/// The installer of Windows works after the app has ended, so only the next start can see a failure.
#[test]
fn the_next_start_says_that_a_version_did_not_take_its_place() -> Answer {
    let world = World::new()?;
    let state = world.start(OLD)?.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    let data = world.folders().data().to_owned();
    std::fs::create_dir_all(&data)?;
    std::fs::write(data.join("updates.json"), r#"{"placing":"0.2.0"}"#)?;
    // Each start says it until somebody has seen it, and a question of the app does not hide it.
    let long_after = SystemTime::now() + Duration::from_hours(100);
    for _ in 0..2 {
        let app = world.start(OLD)?;
        assert!(!app.updates.is_due(long_after));
        app.updates.check(Asked::ByApp, long_after);
        let (step, problem) = failed(app.updates.state())?;
        assert_eq!(step, Step::PutInPlace);
        assert!(matches!(&*problem, Problem::NotInPlace(version) if *version == NEW));
    }
    // A person decides whether it tries again.
    let app = world.start(OLD)?;
    app.updates.was_seen();
    assert!(app.updates.is_due(long_after));
    drop(app);
    assert!(matches!(world.start(OLD)?.updates.state(), State::Unknown));
    Ok(())
}
