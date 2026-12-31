// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::time::{Duration, SystemTime};

use wrensmith_checkpoint::{
    Cause, CheckpointId, Checkpoints, Choice, Found, HasStopped, NeededBy, NewCheckpoint, OldPlace,
    Rule, Step, StoreError, Work,
};

use crate::support::{Answer, World, asked, later, quiet, without_hash};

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
    assert_eq!(world.stores().list()?.stores.len(), 2);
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
    let Found::Choose(found) = world.look_for(&world.game())?.found else {
        return Err("it did not ask".into());
    };
    let [candidate] = &found[..] else {
        return Err(format!("{found:?}").into());
    };
    assert_eq!(candidate.old_place, OldPlace::ThisFolder);
    assert_eq!(candidate.checkpoints, 1);
    let chosen = world.choose(&world.game(), Choice::Use(candidate))?;
    assert_eq!(ids(&chosen)?, [made.id]);
    // It asks once only.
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
        made.push(
            checkpoints
                .record(at(now - day * (age * 10)), &quiet())?
                .checkpoint
                .id,
        );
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
    let first = checkpoints.record(asked("first"), &quiet())?.checkpoint;
    checkpoints.delete(first.id, &quiet())?;
    let second = checkpoints.record(asked("second"), &quiet())?.checkpoint;
    assert!(second.id > first.id);
    // Its files are read again when the store lost them.
    world.write("a", "a")?;
    let third = checkpoints.record(asked("third"), &quiet())?.checkpoint;
    checkpoints.delete(third.id, &quiet())?;
    checkpoints.clean_up(Rule::default(), later(), &quiet())?;
    let fourth = checkpoints.record(asked("fourth"), &quiet())?.checkpoint;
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
                .map_err(|error| text(&error))?
                .checkpoint;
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
    let list = stores.list()?.stores;
    let store = list.first().ok_or("no store")?;
    let project = store.project.as_ref().ok_or("no place")?;
    assert_eq!(*project.raw(), world.game().canonicalize()?);
    assert!(store.bytes > Some(400_000));
    stores.delete(store, &quiet())?;
    assert_eq!(stores.list()?.stores, []);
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
    let two = files.join(format!("{:0>6}.json", second.id.to_string()));
    let mut newer = without_hash(&two)?;
    newer["version"] = 2.into();
    fs::write(two, newer.to_string())?;
    let restored = checkpoints.changes_since(second.id, &quiet());
    assert!(
        matches!(restored, Err(StoreError::TooNew(_))),
        "{restored:?}"
    );
    Ok(())
}

/// With an older date, cleaning up would remove a checkpoint too early.
#[test]
fn a_changed_date_name_or_number_is_noticed() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    let made = world.open()?.record(asked("before"), &quiet())?.checkpoint;
    let file = world.store()?.join("checkpoints/000001.json");
    let right = fs::read_to_string(&file)?;
    let content = without_hash(&file)?;
    let checkpoints = world.open()?;
    for key in ["made", "files", "bytes", "left_out", "label"] {
        let value = &content[key];
        let changed = if value.is_u64() {
            format!("{}", value.as_u64().unwrap_or_default() ^ 1)
        } else {
            "\"behind\"".to_owned()
        };
        let line = |value: &str| format!("\"{key}\": {value}");
        let wrong = right.replacen(&line(&value.to_string()), &line(&changed), 1);
        assert_ne!(wrong, right, "{key}");
        fs::write(&file, wrong)?;
        assert_eq!(checkpoints.check(&quiet())?, [made.id], "{key}");
        assert_eq!(checkpoints.list()?.1, [made.id], "{key}");
        let cleaned = checkpoints.clean_up(Rule { days: 0, newest: 0 }, later(), &quiet());
        assert!(matches!(cleaned, Err(StoreError::Damaged(_))), "{key}");
    }
    // The first versions of the app wrote no hash. The next write gives it one.
    fs::write(&file, content.to_string())?;
    assert_eq!(checkpoints.check(&quiet())?, []);
    checkpoints.keep(made.id, NeededBy::User, &quiet())?;
    assert!(fs::read_to_string(&file)?.contains("sha256"));
    let kept = checkpoints.list()?.0;
    assert_eq!(kept[0].label.as_deref(), Some("before"));
    Ok(())
}

/// Somebody looked at the store, and the system left a file of its own in each folder.
#[test]
fn a_strange_file_in_the_store_stops_nothing() -> Answer {
    let world = World::new()?;
    let checkpoints = world.open()?;
    world.write("large", vec![1; 400_000])?;
    checkpoints.record(asked("one"), &quiet())?;
    let store = world.store()?;
    for folder in ["", "files", "packs", "checkpoints", "unfinished"] {
        fs::write(store.join(folder).join(".DS_Store"), "")?;
    }
    fs::write(world.stores_folder()?.join(".DS_Store"), "")?;
    world.write("large", vec![2; 400_000])?;
    let made = world.record()?;
    checkpoints.clean_up(Rule { days: 0, newest: 1 }, later(), &quiet())?;
    assert_eq!(ids(&checkpoints)?, [made.id]);
    assert!(checkpoints.bytes()? < 500_000);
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
        last = Some(checkpoints.record(asked("one"), &quiet())?.checkpoint.id);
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

/// Somebody moves a project aside and gets it again. Both can be the one with the checkpoints.
#[test]
fn a_new_clone_does_not_take_the_checkpoints_of_the_old_folder() -> Answer {
    let id = format!("version = 1\n\n[project]\nid = \"{}\"\n", "a".repeat(32));
    for has_id in [false, true] {
        let world = World::new()?;
        let write_id = || {
            if has_id {
                world.write("wrensmith.toml", &id)
            } else {
                Ok(())
            }
        };
        write_id()?;
        world.write("a", "work of weeks")?;
        let made = world.record()?;
        let old = world.path("game-old");
        fs::rename(world.game(), &old)?;
        write_id()?;
        world.write("a", "a new clone")?;
        let Found::Choose(found) = world.look_for(&world.game())?.found else {
            return Err("it did not ask".into());
        };
        assert_eq!(found[0].checkpoints, 1);
        // The answer that it is another project leaves the old one its checkpoints.
        assert_eq!(ids(&world.choose(&world.game(), Choice::StartNew)?)?, []);
        assert_eq!(ids(&world.open_at(&old)?)?, [made.id]);
        assert_eq!(ids(&world.open()?)?, []);
        // The question is old by now, so the answer to it counts no more.
        let late = world.choose(&world.game(), Choice::Use(&found[0]));
        assert!(matches!(late, Err(StoreError::Taken)), "{late:?}");
        assert_eq!(ids(&world.open()?)?, [], "it asks nothing");
    }
    Ok(())
}

/// A disk that is not connected looks almost like a folder that somebody deleted.
#[test]
fn a_place_that_is_gone_differs_from_one_that_is_not_connected() -> Answer {
    let world = World::new()?;
    let id = format!("version = 1\n\n[project]\nid = \"{}\"\n", "a".repeat(32));
    let disk = world.path("disk");
    fs::create_dir_all(disk.join("game"))?;
    fs::write(disk.join("game/wrensmith.toml"), &id)?;
    let made = world
        .open_at(&disk.join("game"))?
        .record(asked("one"), &quiet())?
        .checkpoint;
    let other = world.path("download");
    fs::create_dir_all(&other)?;
    fs::write(other.join("wrensmith.toml"), &id)?;
    let place = |world: &World| -> Result<OldPlace, Box<dyn std::error::Error>> {
        match world.look_for(&world.path("download"))?.found {
            Found::Choose(found) => Ok(found[0].old_place),
            Found::Ready(_) => Err("it did not ask".into()),
        }
    };
    fs::rename(&disk, world.path("unplugged"))?;
    assert_eq!(place(&world)?, OldPlace::NotConnected);
    fs::rename(world.path("unplugged"), &disk)?;
    fs::rename(disk.join("game"), disk.join("moved"))?;
    assert_eq!(place(&world)?, OldPlace::Gone);
    // Asking gave nothing away.
    assert_eq!(ids(&world.open_at(&disk.join("moved"))?)?, [made.id]);
    Ok(())
}

/// A store that nobody can use keeps no other project from opening, and the answer names it.
#[test]
fn a_store_that_cannot_be_read_is_told() -> Answer {
    #[derive(Debug)]
    enum Broken {
        Note,
        NoNote,
        List,
    }
    for broken in [Broken::Note, Broken::NoNote, Broken::List] {
        let world = World::new()?;
        world.write("a", "a")?;
        world.record()?;
        let store = world.store()?;
        fs::rename(world.game(), world.path("game-old"))?;
        world.write("a", "a new clone")?;
        let opened = world.look_for(&world.game())?;
        assert!(matches!(opened.found, Found::Choose(_)) && opened.unread.is_empty());
        let note = store.join("project.json");
        match broken {
            Broken::Note => fs::write(&note, "{")?,
            Broken::NoNote => fs::remove_file(&note)?,
            Broken::List => {
                // The disk made a file of the folder with the checkpoints.
                fs::remove_dir_all(store.join("checkpoints"))?;
                fs::write(store.join("checkpoints"), "")?;
            }
        }
        for _ in 0..2 {
            let opened = world.look_for(&world.game())?;
            let [unread] = opened.unread.as_slice() else {
                return Err(format!("{broken:?}: {opened:?}").into());
            };
            assert_eq!(unread.folder, store, "{broken:?}");
        }
        let made = world.record()?;
        assert_eq!(ids(&world.open()?)?, [made.id]);
    }
    Ok(())
}

/// Somebody repairs the store of a project that got a new one in the meantime.
#[test]
fn a_repaired_store_belongs_to_its_project_again() -> Answer {
    // Whether something was recorded in the meantime, and whether the old ones are chosen then.
    for (is_used, takes_old) in [(false, true), (true, true), (true, false)] {
        let world = World::new()?;
        world.write("a", "work of weeks")?;
        let old = [world.record()?.id, world.record()?.id];
        let note = world.store()?.join("project.json");
        let text = fs::read(&note)?;
        fs::write(&note, "{")?;
        let opened = world.look_for(&world.game())?;
        let Found::Ready(checkpoints) = opened.found else {
            return Err("it asks about nothing".into());
        };
        assert_eq!((ids(&checkpoints)?.len(), opened.unread.len()), (0, 1));
        if is_used {
            checkpoints.record(asked("new"), &quiet())?;
        }
        fs::write(&note, &text)?;
        let expected = if is_used {
            let Found::Choose(found) = world.look_for(&world.game())?.found else {
                return Err("two fit, and it did not ask".into());
            };
            assert_eq!(found.len(), 2);
            let count = if takes_old { 2 } else { 1 };
            let chosen = found.iter().find(|one| one.checkpoints == count);
            let chosen = Choice::Use(chosen.ok_or("not in the list")?);
            assert_eq!(ids(&world.choose(&world.game(), chosen)?)?.len(), count);
            count
        } else {
            old.len()
        };
        // It asks no more, and the other one is still there.
        for _ in 0..2 {
            assert_eq!(ids(&world.open()?)?.len(), expected);
        }
        assert_eq!(world.stores().list()?.stores.len(), 2);
    }
    Ok(())
}

/// The new store of the project knows nothing of it, so only this can tell the user.
#[test]
fn a_stopped_restore_in_a_store_that_cannot_be_read_is_told() -> Answer {
    for (broken, expected) in [
        (None, HasStopped::Yes),
        (Some("restoring.json"), HasStopped::Unknown),
    ] {
        let world = crate::stopped::with_a_held_file(b"held text")?;
        for name in ["project.json"].into_iter().chain(broken) {
            fs::write(world.store()?.join(name), "{")?;
        }
        let opened = world.look_for(&world.game())?;
        let [unread] = opened.unread.as_slice() else {
            return Err(format!("{:?}", opened.unread).into());
        };
        assert_eq!(unread.has_stopped_restore, expected);
    }
    let world = World::new()?;
    world.record()?;
    fs::write(world.store()?.join("project.json"), "{")?;
    let opened = world.look_for(&world.game())?;
    let stopped = opened.unread.first().map(|one| one.has_stopped_restore);
    assert_eq!(stopped, Some(HasStopped::No));
    Ok(())
}

#[test]
fn a_store_of_a_later_version_is_left_alone() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    world.record()?;
    let about = world.store()?.join("project.json");
    let mut newer = without_hash(&about)?;
    newer["version"] = 2.into();
    fs::write(&about, newer.to_string())?;
    let later = fs::read(&about)?;
    assert_eq!(ids(&world.open()?)?, []);
    assert_eq!(fs::read(&about)?, later);
    let listed = world.stores().list()?;
    assert_eq!((listed.stores.len(), listed.unread.len()), (1, 1));
    Ok(())
}
