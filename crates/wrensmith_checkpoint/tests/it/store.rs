// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::time::{Duration, SystemTime};

use wrensmith_checkpoint::{
    Cause, CheckpointId, Checkpoints, NeededBy, NewCheckpoint, Rule, Step, StoreError, Work,
};

use crate::support::{Answer, World, asked, later, quiet};

fn at(now: SystemTime) -> NewCheckpoint {
    NewCheckpoint {
        now,
        cause: Cause::Session,
        label: None,
        needed_by: None,
    }
}

fn ids(checkpoints: &Checkpoints) -> Result<Vec<CheckpointId>, StoreError> {
    Ok(checkpoints.list()?.0.iter().map(|one| one.id).collect())
}

#[test]
fn a_project_that_moved_keeps_its_checkpoints() -> Answer {
    let world = World::new()?;
    world.write("a", "1")?;
    let made = world.record()?;
    let moved = world.path("another name");
    fs::rename(world.game(), &moved)?;
    let checkpoints = world.open_at(&moved)?;
    assert_eq!(ids(&checkpoints)?, [made.id]);
    fs::write(moved.join("a"), "2")?;
    checkpoints.restore(made.id, later(), &quiet())?;
    assert_eq!(fs::read(moved.join("a"))?, b"1");
    // A new project in the old place is another one.
    world.write("b", "new")?;
    assert_eq!(ids(&world.open()?)?, []);
    assert_eq!(world.stores().list()?.len(), 2);
    Ok(())
}

#[test]
fn a_copy_and_a_new_clone() -> Answer {
    let id = |sign: &str| format!("version = 1\n\n[project]\nid = \"{}\"\n", sign.repeat(32));
    let world = World::new()?;
    world.write("wrensmith.toml", id("a"))?;
    let made = world.record()?;
    // A copy has the same id beside the first one, so it is a project of its own.
    let copy = world.path("copy");
    fs::create_dir_all(&copy)?;
    fs::copy(
        world.game().join("wrensmith.toml"),
        copy.join("wrensmith.toml"),
    )?;
    assert_eq!(ids(&world.open_at(&copy)?)?, []);
    // Somebody deletes the folder and gets it again.
    fs::remove_dir_all(world.game())?;
    world.write("wrensmith.toml", id("a"))?;
    assert_eq!(ids(&world.open()?)?, [made.id]);
    // Another project takes its place.
    fs::remove_dir_all(world.game())?;
    world.write("wrensmith.toml", id("b"))?;
    assert_eq!(ids(&world.open()?)?, []);
    Ok(())
}

#[test]
fn old_checkpoints_go_and_the_needed_ones_stay() -> Answer {
    let world = World::new()?;
    let checkpoints = world.open()?;
    let day = Duration::from_hours(24);
    let now = later();
    let mut made = Vec::new();
    for age in (0..8_u32).rev() {
        // Each state has something of its own, small and large.
        world.write("small", format!("state {age}"))?;
        world.write("large", vec![u8::try_from(age)?; 400_000])?;
        made.push(checkpoints.record(at(now - day * (age * 10)), &quiet())?.id);
    }
    let [oldest, second, .., before_last, last] = made[..] else {
        return Err("too few".into());
    };
    checkpoints.keep(oldest, NeededBy::User, &quiet())?;
    checkpoints.keep(second, NeededBy::Task("one".into()), &quiet())?;
    let refused = checkpoints.delete(oldest, &quiet());
    assert!(
        matches!(refused, Err(StoreError::StillNeeded(_))),
        "{refused:?}"
    );
    let full = checkpoints.bytes()?;
    let rule = Rule {
        days: 15,
        newest: 1,
    };
    let removed = checkpoints.clean_up(rule, now, &quiet())?;
    assert_eq!(removed.len(), 4);
    assert_eq!(ids(&checkpoints)?, [last, before_last, second, oldest]);
    let left = checkpoints.bytes()?;
    assert!(full - left > 1_500_000, "{full} and {left}");
    // Each one that stayed is whole.
    for (id, state) in [(oldest, 7), (second, 6), (before_last, 1), (last, 0)] {
        checkpoints.restore(id, now, &quiet())?;
        assert_eq!(
            fs::read_to_string(world.game().join("small"))?,
            format!("state {state}")
        );
        assert_eq!(fs::read(world.game().join("large"))?, vec![state; 400_000]);
    }
    // When the task is done, the rule counts again. The newest stay, however old they are.
    checkpoints.release(second, &NeededBy::Task("one".into()), &quiet())?;
    let much_later = now + day * 1_000;
    checkpoints.clean_up(
        Rule {
            days: 15,
            newest: 2,
        },
        much_later,
        &quiet(),
    )?;
    let left = ids(&checkpoints)?;
    assert_eq!(left.len(), 3);
    assert_eq!(left.last(), Some(&oldest));
    Ok(())
}

#[test]
fn a_number_is_never_given_twice() -> Answer {
    let world = World::new()?;
    let checkpoints = world.open()?;
    let first = checkpoints.record(asked("first"), &quiet())?;
    checkpoints.delete(first.id, &quiet())?;
    let second = checkpoints.record(asked("second"), &quiet())?;
    assert!(second.id > first.id);
    // Its files are read again when the store lost them.
    world.write("a", "a")?;
    let third = checkpoints.record(asked("third"), &quiet())?;
    checkpoints.delete(third.id, &quiet())?;
    checkpoints.clean_up(Rule::default(), later(), &quiet())?;
    let fourth = checkpoints.record(asked("fourth"), &quiet())?;
    let file = checkpoints.file(fourth.id, "a".as_ref(), 9, &quiet())?;
    assert_eq!(file.as_deref(), Some(&b"a"[..]));
    Ok(())
}

/// Two sessions, each with its own agent, on one project.
#[test]
fn sessions_do_not_get_in_each_others_way() -> Answer {
    let world = World::new()?;
    for number in 0..50 {
        world.write(&format!("{number}"), format!("{number}"))?;
    }
    let first = world.record()?;
    let works = |number: usize| -> Result<(), String> {
        let text = |error: &dyn std::fmt::Display| error.to_string();
        let checkpoints = world.open().map_err(|error| text(&error))?;
        for round in 0..6 {
            let name = format!("session {number}");
            world
                .write(&name, format!("{round}"))
                .map_err(|error| text(&error))?;
            let made = checkpoints
                .record(asked(&name), &quiet())
                .map_err(|error| text(&error))?;
            // Each one sees at least its own work.
            let file = checkpoints.file(made.id, name.as_ref(), 9, &quiet());
            let file = file.map_err(|error| text(&error))?;
            if file != Some(format!("{round}").into_bytes()) {
                return Err(format!("{made:?}: {file:?}"));
            }
            let cleaned = checkpoints.clean_up(
                Rule {
                    days: 0,
                    newest: 40,
                },
                later(),
                &quiet(),
            );
            cleaned.map_err(|error| text(&error))?;
        }
        Ok(())
    };
    let answers: Vec<_> = std::thread::scope(|scope| {
        let sessions: Vec<_> = (0..4)
            .map(|number| scope.spawn(move || works(number)))
            .collect();
        sessions
            .into_iter()
            .map(std::thread::ScopedJoinHandle::join)
            .collect()
    });
    for answer in answers {
        answer.map_err(|_panic| "a session ended")??;
    }
    let checkpoints = world.open()?;
    let (list, broken) = checkpoints.list()?;
    assert_eq!((list.len(), broken.len()), (25, 0));
    let restored = world.restore(first.id)?;
    assert_eq!(restored.removed.len(), 4);
    Ok(())
}

#[test]
fn whoever_waits_for_another_session_can_stop() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    let checkpoints = world.open()?;
    let waited = std::sync::atomic::AtomicBool::new(false);
    let inner = |progress: wrensmith_checkpoint::Progress| {
        if progress.step == Step::Waiting {
            waited.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    };
    let goes_on = || !waited.load(std::sync::atomic::Ordering::Relaxed);
    let second = std::sync::Mutex::new(None);
    // The first one is in the middle, and holds the store.
    let outer = |progress: wrensmith_checkpoint::Progress| {
        if progress.step == Step::Reading {
            let answer = checkpoints.record(asked("two"), &Work::new(&inner, &goes_on));
            if let Ok(mut second) = second.lock() {
                *second = Some(matches!(answer, Err(StoreError::Stopped)));
            }
        }
    };
    checkpoints.record(asked("one"), &Work::new(&outer, &|| true))?;
    assert_eq!(second.into_inner()?, Some(true));
    Ok(())
}

#[test]
fn a_store_is_private_and_can_be_deleted() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    world.write("large", vec![0; 400_000])?;
    world.record()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut waiting = vec![world.stores_folder()?];
        while let Some(path) = waiting.pop() {
            let found = path.symlink_metadata()?;
            assert_eq!(found.permissions().mode() & 0o077, 0, "{}", path.display());
            if found.is_dir() {
                for entry in path.read_dir()? {
                    waiting.push(entry?.path());
                }
            }
        }
    }
    let stores = world.stores();
    let list = stores.list()?;
    let store = list.first().ok_or("no store")?;
    assert_eq!(*store.project.raw(), world.game().canonicalize()?);
    assert!(store.bytes > 400_000);
    stores.delete(store, &quiet())?;
    assert_eq!(stores.list()?, []);
    assert_eq!(ids(&world.open()?)?, []);
    Ok(())
}

/// A broken file of one checkpoint hides none of the others.
#[test]
fn a_broken_file_is_told() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    let (first, second) = (world.record()?, world.record()?);
    let folder = world.stores_folder()?;
    let store = folder
        .read_dir()?
        .flatten()
        .find(|entry| entry.path().is_dir())
        .ok_or("none")?;
    let files = store.path().join("checkpoints");
    let one = files.join(format!("{:0>6}.json", first.id.to_string()));
    fs::write(&one, "{")?;
    let checkpoints = world.open()?;
    let (list, broken) = checkpoints.list()?;
    assert_eq!((list.len(), broken), (1, vec![first.id]));
    let cleaned = checkpoints.clean_up(Rule::default(), later(), &quiet());
    assert!(
        matches!(cleaned, Err(StoreError::Damaged(_))),
        "{cleaned:?}"
    );
    checkpoints.delete(first.id, &quiet())?;
    checkpoints.clean_up(Rule::default(), later(), &quiet())?;
    world.write("a", "b")?;
    checkpoints.restore(second.id, later(), &quiet())?;
    assert_eq!(fs::read(world.game().join("a"))?, b"a");
    // One from a later version of the app is left alone.
    let text = fs::read_to_string(files.join(format!("{:0>6}.json", second.id.to_string())))?;
    let newer = text.replacen("\"version\": 1", "\"version\": 2", 1);
    fs::write(
        files.join(format!("{:0>6}.json", second.id.to_string())),
        newer,
    )?;
    let restored = checkpoints.changes_since(second.id, &quiet());
    assert!(
        matches!(restored, Err(StoreError::TooNew(_))),
        "{restored:?}"
    );
    Ok(())
}

/// Small files of several checkpoints stand together, and the room of the old ones comes free as well.
#[test]
fn the_room_of_small_files_comes_free() -> Answer {
    let world = World::new()?;
    let checkpoints = world.open()?;
    world.write("stays", vec![1; 20_000])?;
    let mut last = None;
    for state in 0..5_u8 {
        world.write("changes", vec![state; 200_000])?;
        last = Some(checkpoints.record(asked("one"), &quiet())?.id);
    }
    let last = last.ok_or("none")?;
    let full = checkpoints.bytes()?;
    checkpoints.clean_up(Rule { days: 0, newest: 1 }, later(), &quiet())?;
    let left = checkpoints.bytes()?;
    assert!(full > 1_000_000 && left < 250_000, "{full} and {left}");
    // The one that stayed was in the file with the first state.
    for (name, bytes) in [("stays", vec![1; 20_000]), ("changes", vec![4; 200_000])] {
        let file = checkpoints.file(last, name.as_ref(), 1_000_000, &quiet())?;
        assert_eq!(file, Some(bytes), "{name}");
    }
    Ok(())
}
