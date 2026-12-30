// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Other kinds of disks. Connect them in a folder, name it in `WRENSMITH_TEST_DISKS`, and run
//! `cargo nextest run -p wrensmith_checkpoint --run-ignored only disks`. In that folder are:
//!
//! - `fat` and `hfs`: disks that keep the time of a change in steps of one or two seconds
//! - `host/game/disk`: a second disk inside a project
//! - `full`: a disk of about 40 MB
//!
//! The tests with `disk_of_its_own` make one themselves, on macOS.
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
            let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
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
            let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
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
        let made = world.open()?.record(asked("one"), &quiet())?.checkpoint;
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

/// A disk in a project that a test can take away.
#[cfg(target_os = "macos")]
struct Disk {
    image: PathBuf,
    at: PathBuf,
}

#[cfg(target_os = "macos")]
impl Disk {
    #[expect(clippy::disallowed_types, reason = "only the system makes disks")]
    fn tool(arguments: &[&std::ffi::OsStr]) -> Answer {
        let done = std::process::Command::new("/usr/bin/hdiutil")
            .args(arguments)
            .output()?;
        if done.status.success() {
            Ok(())
        } else {
            Err(format!("{arguments:?}: {done:?}").into())
        }
    }

    fn make(world: &World, name: &str, format: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Self::make_at(world, name, format, world.game().join("disk"))
    }

    fn make_at(
        world: &World,
        name: &str,
        format: &str,
        at: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let image = world.path(name).with_extension("dmg");
        let start = ["create", "-size", "20m", "-fs", format].map(AsRef::as_ref);
        Self::tool(&[&start[..], &[image.as_os_str()]].concat())?;
        Self::connected(image, at)
    }

    fn connected(image: PathBuf, at: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        fs::create_dir_all(&at)?;
        let disk = Self { image, at };
        disk.connect()?;
        Ok(disk)
    }

    fn connect(&self) -> Answer {
        let start = ["attach", "-nobrowse", "-mountpoint"].map(AsRef::as_ref);
        let places = [self.at.as_os_str(), self.image.as_os_str()];
        Self::tool(&[&start[..], &places[..]].concat())
    }

    fn take_away(&self) -> Answer {
        let words = ["detach", "-force"].map(AsRef::as_ref);
        Self::tool(&[&words[..], &[self.at.as_os_str()]].concat())
    }
}

#[cfg(target_os = "macos")]
impl Drop for Disk {
    fn drop(&mut self) {
        let _gone = self.take_away();
    }
}

/// A restore that ended in the middle, with a text that somebody wrote to an open file after it.
#[cfg(target_os = "macos")]
fn stopped_with_a_held_file(format: &str) -> Result<(Disk, World), Box<dyn std::error::Error>> {
    use std::io::Write as _;
    let world = World::new()?;
    let disk = Disk::make(&world, "disk.dmg", format)?;
    for text in ["first", "second"] {
        world.write("disk/a", text)?;
        world.write("disk/z", text)?;
        if text == "first" {
            world.record()?;
        }
    }
    let mut held = fs::File::options().write(true).open(disk.at.join("a"))?;
    assert!(!crate::stopped::restore_and_end(
        world.around(),
        "changing 1"
    )?);
    held.write_all(b"held text")?;
    Ok((disk, world))
}

/// Our folder lies on the disk, and no other folder there may take a file.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_that_becomes_a_repository() -> Answer {
    for way in [
        wrensmith_checkpoint::Way::On,
        wrensmith_checkpoint::Way::Back,
    ] {
        let (disk, world) = stopped_with_a_held_file("APFS")?;
        world.write("disk/.git/HEAD", "ref: refs/heads/main\n")?;
        world.write("disk/a", "written since")?;
        let checkpoints = world.open()?;
        checkpoints.finish(way, SystemTime::now(), &quiet())?;
        assert_eq!(checkpoints.unfinished(&quiet())?, None);
        assert_eq!(fs::read(disk.at.join("a"))?, b"written since");
        let newest = checkpoints.list()?.0.first().ok_or("none")?.id;
        let held = checkpoints.file(newest, "a 1".as_ref(), 99, &quiet())?;
        assert_eq!(held.as_deref(), Some(&b"held text"[..]), "{way:?}");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_that_is_away_while_a_restore_ends() -> Answer {
    for way in [
        wrensmith_checkpoint::Way::On,
        wrensmith_checkpoint::Way::Back,
    ] {
        let (disk, world) = stopped_with_a_held_file("APFS")?;
        disk.take_away()?;
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
        assert_eq!(finished.ok_or("nothing")?.not_connected.len(), 1);
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        disk.connect()?;
        let back = checkpoints.fetch_from_disks(&quiet())?;
        let [one] = back.as_slice() else {
            return Err(format!("{way:?}: {back:?}").into());
        };
        assert_eq!(fs::read(world.game().join(one.now.raw()))?, b"held text");
    }
    Ok(())
}

/// Two games, each the first folder of a disk of its own. A disk with FAT has the same mark as another one.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_for_each_of_two_games() -> Answer {
    use std::time::Duration;
    use wrensmith_checkpoint::Found;
    for format in ["ExFAT", "MS-DOS"] {
        for has_ids in [true, false] {
            let world = World::new()?;
            let make = |name: &str| Disk::make_at(&world, name, format, world.path(name));
            let (one, two) = (make("one")?, make("two")?);
            let long_ago = SystemTime::now() - Duration::from_hours(1);
            for (disk, text) in [(&one, "work of one"), (&two, "work of two")] {
                fs::write(disk.at.join("scene"), text)?;
                let file = fs::File::options()
                    .write(true)
                    .open(disk.at.join("scene"))?;
                file.set_modified(long_ago)?;
                if has_ids {
                    let id = if text.ends_with("one") { "1" } else { "2" }.repeat(32);
                    let text = format!("version = 1\n[project]\nid = \"{id}\"\n");
                    fs::write(disk.at.join("wrensmith.toml"), text)?;
                }
            }
            let first = world.open_at(&one.at)?;
            first.record(asked("one"), &quiet())?;
            let second = match world.look_for(&two.at)?.found {
                Found::Ready(checkpoints) if has_ids => *checkpoints,
                Found::Choose(_) if !has_ids => {
                    world.choose(&two.at, wrensmith_checkpoint::Choice::StartNew)?
                }
                found => return Err(format!("{format} {has_ids}: {found:?}").into()),
            };
            assert_eq!(second.list()?.0, []);
            // Even in the place of the first one nothing is taken for unchanged.
            one.take_away()?;
            two.take_away()?;
            let moved = Disk::connected(two.image.clone(), one.at.clone())?;
            let id = first
                .record(asked("the other one"), &quiet())?
                .checkpoint
                .id;
            let text = first.file(id, "scene".as_ref(), 99, &quiet())?;
            assert_eq!(text.as_deref(), Some(&b"work of two"[..]), "{format}");
            drop(moved);
        }
    }
    Ok(())
}

/// The first folder of such a disk has the same mark on each of them.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_with_another_one_in_its_place() -> Answer {
    for format in ["ExFAT", "MS-DOS"] {
        let (disk, world) = stopped_with_a_held_file(format)?;
        disk.take_away()?;
        let checkpoints = world.open()?;
        {
            let _other = Disk::make(&world, "other.dmg", format)?;
            let way = wrensmith_checkpoint::Way::Back;
            let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
            assert_eq!(finished.ok_or("nothing")?.not_connected.len(), 1);
            assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        }
        disk.connect()?;
        let back = checkpoints.fetch_from_disks(&quiet())?;
        let [one] = back.as_slice() else {
            return Err(format!("{format}: {back:?}").into());
        };
        let text = fs::read(world.game().join(one.now.raw()))?;
        assert!(text.starts_with(b"held text"), "{format}");
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
    }
    Ok(())
}
