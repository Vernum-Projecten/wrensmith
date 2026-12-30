// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![cfg(unix)]

use std::fs::{self, Permissions, set_permissions};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

use wrensmith_checkpoint::{Progress, RestoreError, Step, Work};

use crate::stopped::restore_and_end;
use crate::support::{Answer, World, differences, quiet};

fn mode(path: &Path) -> std::io::Result<u32> {
    Ok(path.symlink_metadata()?.permissions().mode() & 0o777)
}

fn give(world: &World, name: &str, mode: u32) -> std::io::Result<()> {
    set_permissions(world.game().join(name), Permissions::from_mode(mode))
}

/// Finds everything in our folders in the project that somebody else could read.
fn readable(game: &Path) -> std::io::Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in game.read_dir()? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(".wrensmith") && mode(&entry.path())? & 0o077 != 0 {
            found.push(name);
        }
    }
    Ok(found)
}

#[test]
fn rights_come_back_and_nobody_else_reads_in_between() -> Answer {
    let world = World::new()?;
    let all = [
        ("own", 0o600),
        ("shared", 0o644),
        ("run.sh", 0o750),
        ("read only", 0o444),
        ("private/diary", 0o640),
        ("large", 0o600),
        ("private", 0o700),
        ("closed", 0o555),
    ];
    for name in [
        "own",
        "shared",
        "run.sh",
        "read only",
        "private/diary",
        "closed/file",
    ] {
        world.write(name, "secret")?;
    }
    world.write("large", vec![1; 400_000])?;
    for (name, mode) in all {
        give(&world, name, mode)?;
    }
    let made = world.record()?;
    // Some are gone, and the others are open to everyone.
    fs::remove_dir_all(world.game().join("private"))?;
    for name in ["own", "large", "read only"] {
        fs::remove_file(world.game().join(name))?;
    }
    for name in ["shared", "run.sh", "closed"] {
        give(&world, name, 0o777)?;
    }
    world.write("closed/file", "changed")?;
    let game = world.game();
    let seen = Mutex::new(Vec::new());
    let progress = |progress: Progress| {
        if matches!(progress.step, Step::Preparing | Step::Changing)
            && let Ok(mut seen) = seen.lock()
        {
            seen.push(readable(&game).map_err(|error| error.to_string()));
        }
    };
    let checkpoints = world.open()?;
    let work = Work::new(&progress, &|| true);
    let restored = checkpoints.restore(made.id, SystemTime::now(), &work)?;
    assert_eq!(restored.kept, []);
    let seen = seen.into_inner()?;
    assert!(seen.len() > 5);
    assert!(
        seen.iter().all(|found| *found == Ok(Vec::new())),
        "{seen:?}"
    );
    for (name, expected) in all {
        assert_eq!(mode(&world.game().join(name))?, expected, "{name}");
    }
    // Going back opens the folder that is closed now, because it was open then.
    checkpoints.restore(restored.before, SystemTime::now(), &quiet())?;
    assert_eq!(mode(&world.game().join("closed"))?, 0o777);
    assert_eq!(fs::read(world.game().join("closed/file"))?, b"changed");
    assert!(!world.game().join("private").exists());
    Ok(())
}

#[test]
fn a_crash_leaves_nothing_that_others_can_read() -> Answer {
    let world = World::new()?;
    for name in ["own", "z"] {
        world.write(name, "secret")?;
        give(&world, name, 0o600)?;
    }
    world.record()?;
    for name in ["own", "z"] {
        fs::remove_file(world.game().join(name))?;
    }
    assert!(!restore_and_end(world.around(), "changing 0")?);
    let ours = world.game().read_dir()?.count();
    assert_eq!(ours, 1);
    assert_eq!(readable(&world.game())?, Vec::<String>::new());
    Ok(())
}

/// A folder that a restore closes can be opened by the way back.
#[test]
fn a_closed_folder_that_came_back_can_go_again() -> Answer {
    let world = World::new()?;
    world.write("closed/file", "1")?;
    give(&world, "closed", 0o555)?;
    let made = world.record()?;
    give(&world, "closed", 0o755)?;
    fs::remove_dir_all(world.game().join("closed"))?;
    let present = world.there()?;
    let restored = world.restore(made.id)?;
    assert_eq!(mode(&world.game().join("closed"))?, 0o555);
    world.restore(restored.before)?;
    assert_eq!(differences(&present, &world.there()?), Vec::<String>::new());
    Ok(())
}

#[test]
fn a_folder_that_may_not_change_is_told_before_anything_changes() -> Answer {
    for closed in [0o555, 0o000] {
        let world = World::new()?;
        world.write("a", "1")?;
        world.write("closed/b", "1")?;
        give(&world, "closed", closed)?;
        let made = if closed == 0 {
            give(&world, "closed", 0o755)?;
            world.record()?
        } else {
            world.record()?
        };
        give(&world, "closed", 0o755)?;
        world.write("a", "2")?;
        world.write("closed/b", "2")?;
        give(&world, "closed", closed)?;
        if fs::write(world.game().join("closed/probe"), "").is_ok() {
            // The administrator writes everywhere.
            return Ok(());
        }
        let checkpoints = world.open()?;
        let refused = checkpoints.restore(made.id, SystemTime::now(), &quiet());
        let Err(RestoreError::NoRights(folders)) = &refused else {
            return Err(format!("{refused:?}").into());
        };
        let folders: Vec<_> = folders.iter().map(ToString::to_string).collect();
        assert_eq!(folders, ["closed"]);
        assert_eq!(fs::read(world.game().join("a"))?, b"2");
        assert_eq!(checkpoints.unfinished(&quiet())?, None);
        assert_eq!(readable(&world.game())?, Vec::<String>::new());
        give(&world, "closed", 0o755)?;
        assert_eq!(world.game().join("closed").read_dir()?.count(), 1);
        checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
        assert_eq!(fs::read(world.game().join("closed/b"))?, b"1");
    }
    Ok(())
}
