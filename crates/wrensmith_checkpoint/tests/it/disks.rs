// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Other kinds of disks. Connect them in a folder, name it in `WRENSMITH_TEST_DISKS`, and run
//! `cargo nextest run -p wrensmith_checkpoint --run-ignored only disks`. In that folder are:
//!
//! - `fat` and `hfs`: disks that keep the time of a change in steps of one or two seconds
//! - `host/game/disk`: a second disk inside a project
//! - `full`: a disk of about 40 MB
//!
//! With `TMPDIR` on one of them the random tests run there as well.

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use wrensmith_checkpoint::{Progress, Rule, Step, StoreError, WhyKept, Work};

use crate::support::{Answer, World, asked, differences, link, quiet};

fn disks() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let disks = std::env::var_os("WRENSMITH_TEST_DISKS");
    Ok(disks.ok_or("WRENSMITH_TEST_DISKS is not set")?.into())
}

fn world(place: &str) -> Result<(tempfile::TempDir, World), Box<dyn std::error::Error>> {
    let around = tempfile::tempdir_in(disks()?.join(place))?;
    fs::create_dir_all(around.path().join("game"))?;
    let world = World::of(around.path().to_owned());
    Ok((around, world))
}

/// Both contents are as long as each other, and written in the same moment for such a disk.
#[test]
#[ignore = "it needs disks of other kinds"]
fn a_change_in_the_same_moment_is_not_lost() -> Answer {
    for place in ["fat", "hfs"] {
        let (_around, world) = world(place)?;
        let checkpoints = world.open()?;
        for round in 0..10 {
            for name in ["replaced", "removed"] {
                world.write(name, format!("{round:03} old"))?;
            }
            fs::remove_file(world.game().join("removed"))?;
            let made = checkpoints.record(asked("one"), &quiet())?;
            for name in ["replaced", "removed"] {
                world.write(name, format!("{round:03} now"))?;
            }
            let game = world.game();
            let late = format!("{round:03} new");
            let progress = |progress: Progress| {
                if progress.step == Step::Preparing {
                    for name in ["replaced", "removed"] {
                        let _written = fs::write(game.join(name), &late);
                    }
                }
            };
            let work = Work::new(&progress, &|| true);
            let restored = checkpoints.restore(made.id, SystemTime::now(), &work)?;
            for name in ["replaced", "removed"] {
                let now = fs::read_to_string(world.game().join(name))?;
                assert_eq!(now, late, "{place} {round} {name}");
            }
            let is_late = |(_, why): &(_, WhyKept)| *why == WhyKept::ChangedMeanwhile;
            assert!(restored.kept.len() >= 2 && restored.kept.iter().all(is_late));
        }
    }
    Ok(())
}

/// The write comes after the file moved, and leaves its size and its time as they were.
#[test]
#[ignore = "it needs disks of other kinds"]
fn a_write_to_an_open_file_in_the_same_moment_is_not_lost() -> Answer {
    use std::io::Write as _;
    for place in ["fat", "hfs"] {
        let (_around, world) = world(place)?;
        let checkpoints = world.open()?;
        for round in 0..8 {
            for name in ["a", "z"] {
                world.write(name, format!("{round:03} old"))?;
            }
            let made = checkpoints.record(asked("one"), &quiet())?;
            for name in ["a", "z"] {
                world.write(name, format!("{round:03} now"))?;
            }
            let open = fs::File::options()
                .write(true)
                .open(world.game().join("a"))?;
            let open = std::sync::Mutex::new(Some(open));
            let late = format!("{round:03} new");
            let progress = |progress: Progress| {
                if progress.step == Step::Changing
                    && progress.done == 2
                    && let Ok(mut open) = open.lock()
                    && let Some(mut file) = open.take()
                {
                    let _written = file.write_all(late.as_bytes());
                }
            };
            let work = Work::new(&progress, &|| true);
            checkpoints.restore(made.id, SystemTime::now(), &work)?;
            let now = fs::read_to_string(world.game().join("a"))?;
            assert_eq!(now, late, "{place} {round}");
        }
    }
    Ok(())
}

/// Such a disk cannot exchange two files in one step, so everything goes the longer way.
#[test]
#[ignore = "it needs disks of other kinds"]
fn a_project_on_another_kind_of_disk_comes_back() -> Answer {
    for place in ["fat", "hfs"] {
        let (_around, world) = world(place)?;
        world.write("folder/a", "1")?;
        world.write("large", vec![1; 400_000])?;
        world.write("gone", "1")?;
        let made = world.open()?.record(asked("one"), &quiet())?;
        let mut then = world.there()?;
        then.retain(|name, _| !name.contains("._"));
        world.write("folder/a", "2")?;
        world.write("large", vec![2; 400_000])?;
        world.write("new", "2")?;
        fs::remove_file(world.game().join("gone"))?;
        let mut now = world.there()?;
        now.retain(|name, _| !name.contains("._"));
        let restored = world.restore(made.id)?;
        // macOS keeps attributes in files of its own there, and makes them whenever it likes.
        let there = || -> Result<_, Box<dyn std::error::Error>> {
            let mut there = world.there()?;
            there.retain(|name, _| !name.contains("._"));
            Ok(there)
        };
        assert_eq!(
            differences(&then, &there()?),
            Vec::<String>::new(),
            "{place}"
        );
        world.restore(restored.before)?;
        assert_eq!(
            differences(&now, &there()?),
            Vec::<String>::new(),
            "{place}"
        );
    }
    Ok(())
}

/// A file gets another name only on its own disk, and nothing outside the project may change.
#[test]
#[ignore = "it needs disks of other kinds"]
fn a_second_disk_in_a_project_comes_back() -> Answer {
    let world = World::of(disks()?.join("host"));
    fs::write(world.path("victim"), "outside")?;
    for name in ["scene", "folder/a", "gone"] {
        world.write(&format!("disk/{name}"), "1")?;
    }
    world.write("beside", "1")?;
    let made = world.record()?;
    for name in ["disk/scene", "disk/folder/a", "disk/new", "beside"] {
        world.write(name, "2")?;
    }
    fs::remove_file(world.game().join("disk/gone"))?;
    let trap = world.game().join("disk/.scene.wrensmith-tmp");
    link(&world.path("victim"), &trap)?;
    let restored = world.restore(made.id)?;
    assert_eq!(restored.kept, []);
    for name in ["disk/scene", "disk/folder/a", "disk/gone", "beside"] {
        assert_eq!(fs::read(world.game().join(name))?, b"1", "{name}");
    }
    assert!(!world.game().join("disk/new").exists());
    assert_eq!(fs::read(world.path("victim"))?, b"outside");
    for folder in [world.game(), world.game().join("disk")] {
        for entry in folder.read_dir()? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            assert!(!name.starts_with(".wrensmith-restoring"), "{name}");
        }
    }
    fs::remove_file(trap)?;
    Ok(())
}

#[test]
#[ignore = "it needs disks of other kinds"]
fn a_full_disk_does_not_stay_full() -> Answer {
    let (_around, world) = world("full")?;
    world.write("small", "small")?;
    let checkpoints = world.open()?;
    checkpoints.record(asked("one"), &quiet())?;
    let before = checkpoints.bytes()?;
    // The project lies on a disk with room, so nothing is shared.
    let far = World::new()?;
    far.write("large", vec![3; 60_000_000])?;
    let far_game = far.game();
    let far = world.open_at(&far_game)?;
    for _ in 0..3 {
        let full = far.record(asked("too large"), &quiet());
        assert!(matches!(full, Err(StoreError::DiskFull)), "{full:?}");
    }
    assert!(far.bytes()? < 100_000);
    far.clean_up(Rule::default(), SystemTime::now(), &quiet())?;
    assert_eq!(checkpoints.bytes()?, before);
    checkpoints.record(asked("two"), &quiet())?;
    Ok(())
}
