// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app that ends in the middle of an update, as in a crash or a power cut.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, SystemTime};

use wrensmith_project::{Build, Folders};
use wrensmith_update::{Asked, Keys, Next, Problem, Source, State, Step};

#[cfg(target_os = "macos")]
use crate::disk::Disk;
use crate::support::{Answer, App, NEW, OLD, World, failed, setup};

const AT: &str = "WRENSMITH_TEST_AT";
const WORLD: &str = "WRENSMITH_TEST_WORLD";

/// The code of a program that came to the end.
const WHOLE: i32 = 41;

/// Updates the app, and ends this program at once at a step. The other tests start it, and otherwise it
/// does nothing.
#[test]
fn an_app_that_ends_in_the_middle() -> Answer {
    let (Ok(at), Ok(world)) = (std::env::var(AT), std::env::var(WORLD)) else {
        return Ok(());
    };
    let lines: Vec<&str> = world.lines().collect();
    let [address, versions, packages, folder, installed] = lines[..] else {
        return Err("no world".into());
    };
    let keys = |key: &str| Keys {
        key: key.into(),
        other: None,
    };
    let source = Source {
        address: address.into(),
        versions: keys(versions),
        packages: keys(packages),
        app: "eu.wrensmith.Test".into(),
        line: "0.x".into(),
    };
    let folders = Folders::inside(&PathBuf::from(folder), Build::Release);
    let app = App::open(setup(OLD, source, folders, installed.into())?);
    let (step, wait) = at.split_once(' ').ok_or("no step")?;
    let wait = Duration::from_micros(wait.parse()?);
    let end_at = |now: &str| {
        if now == step {
            thread::spawn(move || {
                thread::sleep(wait);
                std::process::abort();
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
    let source = world.source();
    let about = [
        source.address,
        source.versions.key,
        source.packages.key,
        world.path().join("app").display().to_string(),
        world.app.display().to_string(),
    ];
    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "stopped::an_app_that_ends_in_the_middle",
            "--nocapture",
        ])
        .env(AT, at)
        .env(WORLD, about.join("\n"))
        .output()?;
    match output.status.code() {
        Some(WHOLE) => Ok(true),
        Some(0 | 101) => Err(format!("{at}: {output:?}").into()),
        _ => Ok(false),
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
            assert_eq!(world.beside()?, Vec::<String>::new(), "{at}");
            let state = app.fetch()?;
            assert!(matches!(state, State::Ready(_)), "{at}: {state:?}");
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

/// These disks have no swap, so the old app moves away before the new one comes.
#[cfg(target_os = "macos")]
#[test]
fn an_end_on_a_disk_without_the_swap_loses_no_app() -> Answer {
    for kind in ["HFS+", "ExFAT", "MS-DOS"] {
        let disk = Disk::find(kind)?.ok_or("no disk")?;
        let mut world = World::new()?;
        let place = disk.place.join("Applications");
        std::fs::create_dir_all(&place)?;
        world.app = crate::package::app(&place, "0.1.0")?;
        goes_on_in(&world, &[("placing", &[500, 5_000])])
            .map_err(|error| format!("{kind}: {error}"))?;
    }
    Ok(())
}

/// The moment between the two moves is too short to hit each time, so this makes what it leaves.
#[cfg(unix)]
#[test]
fn an_app_that_had_moved_away_comes_back() -> Answer {
    let world = World::new()?;
    let mut name = std::ffi::OsString::from(".");
    name.push(world.app.file_name().ok_or("no name")?);
    name.push(format!(".update-{}-x", rustix::process::getuid().as_raw()));
    let folder = world.app.with_file_name(name);
    std::fs::create_dir_all(&folder)?;
    std::fs::rename(&world.app, folder.join("old"))?;
    let app = world.start(OLD)?;
    assert_eq!(world.installed()?, "0.1.0");
    assert_eq!(world.beside()?, Vec::<String>::new());
    let state = app.fetch()?;
    assert!(matches!(state, State::Ready(_)), "{state:?}");
    Ok(())
}

/// Another app can use the same library, and a file with something in it is no probe.
#[cfg(unix)]
#[test]
fn the_probe_of_a_killed_app_goes_away() -> Answer {
    let world = World::new()?;
    let probe = world.app.with_file_name(".gpui-updater-probe-1-2");
    let other = world.app.with_file_name(".gpui-updater-probe-of-somebody");
    std::fs::write(&probe, "")?;
    std::fs::write(&other, "text")?;
    drop(world.start(OLD)?);
    assert!(!probe.exists());
    assert!(other.exists());
    Ok(())
}

/// The installer of Windows works after the app has ended, so only the next start can see a failure.
#[test]
fn the_next_start_says_that_a_version_did_not_take_its_place() -> Answer {
    let world = World::empty()?;
    let data = world.folders().data().to_owned();
    std::fs::create_dir_all(&data)?;
    std::fs::write(data.join("updates.json"), r#"{"placing":"0.2.0"}"#)?;
    let (step, problem) = failed(world.start(OLD)?.updates.state())?;
    assert_eq!(step, Step::PutInPlace);
    assert!(matches!(&*problem, Problem::NotInPlace(version) if *version == NEW));
    // It says so once.
    assert!(matches!(world.start(OLD)?.updates.state(), State::Unknown));
    Ok(())
}
