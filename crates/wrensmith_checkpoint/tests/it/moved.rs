// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A crash leaves a folder of ours in a folder of the project, and that one gets another name.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use wrensmith_checkpoint::{Progress, Rule, Step, StoreError, Way, Work};

use crate::stopped::{is_somewhere, lies_on_a_disk, with_a_held_file};
use crate::support::{Answer, World, asked, later, quiet};

const HELD: &[u8] = b"held text";
const WAYS: [Way; 2] = [Way::On, Way::Back];

/// Leaves a text in a folder of ours in `folder`, as if a disk begins there.
fn stopped(is_on_a_disk: bool) -> Result<World, Box<dyn std::error::Error>> {
    let world = with_a_held_file(HELD)?;
    lies_on_a_disk(&world, "folder")?;
    if !is_on_a_disk {
        // The first folder can belong to the system, and then ours stands further down.
        let note = world.store()?.join("restoring.json");
        let mut text: serde_json::Value = serde_json::from_slice(&fs::read(&note)?)?;
        let disk = text.pointer_mut("/tries/0/folders/0/disk");
        *disk.ok_or("no disk")? = serde_json::Value::Null;
        fs::write(note, serde_json::to_vec(&text)?)?;
    }
    Ok(world)
}

/// Asks for the end of everything: nothing waits, and none of our folders stays.
fn is_over(world: &World, case: &str) -> Answer {
    let checkpoints = world.open()?;
    assert!(is_somewhere(world, HELD)?, "{case}");
    assert_eq!(checkpoints.unfinished(&quiet())?, None, "{case}");
    assert_eq!(checkpoints.fetch_from_disks(&quiet())?, [], "{case}");
    assert_eq!(checkpoints.waits_for(&quiet())?.len(), 0, "{case}");
    let there = world.there()?;
    let mut ours = there.keys().filter(|name| name.contains(".wrensmith-"));
    assert_eq!(ours.next(), None, "{case}");
    Ok(())
}

/// A disk that is connected elsewhere, a part of a disk with Btrfs, or a folder above it: each of them can
/// get another name, and ours in it goes along.
#[test]
fn a_text_is_found_when_a_folder_above_it_gets_another_name() -> Answer {
    for way in WAYS {
        for is_on_a_disk in [true, false] {
            for (to, is_replaced, is_stopped) in [
                ("other", false, false),
                ("other", true, false),
                ("deep/other", false, true),
            ] {
                let case = format!("{way:?} {is_on_a_disk} {to} {is_replaced}");
                let world = stopped(is_on_a_disk)?;
                let checkpoints = world.open()?;
                if is_stopped {
                    let work = Work::new(&|_| {}, &|| false);
                    assert!(checkpoints.finish(way, SystemTime::now(), &work).is_err());
                }
                fs::create_dir_all(world.game().join("deep"))?;
                fs::rename(world.game().join("folder"), world.game().join(to))?;
                if is_replaced {
                    world.write("folder/a", "of another folder")?;
                }
                let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
                let finished = finished.ok_or("nothing to finish")?;
                let [given] = finished.given_back.as_slice() else {
                    return Err(format!("{case}: {:?}", finished.given_back).into());
                };
                // The way on can replace it, and then this checkpoint has it.
                let id = given.checkpoint.ok_or("no checkpoint")?;
                let text = checkpoints.file(id, given.now.raw(), 99, &quiet())?;
                assert_eq!(text.as_deref(), Some(HELD), "{case}");
                assert_eq!(
                    (finished.not_connected.len(), finished.not_found.len()),
                    (0, 0)
                );
                is_over(&world, &case)?;
            }
        }
    }
    Ok(())
}

#[test]
fn a_disk_that_comes_back_with_another_name_is_found() -> Answer {
    for way in WAYS {
        let world = stopped(true)?;
        let (folder, away) = (world.game().join("folder"), world.path("away"));
        fs::rename(&folder, &away)?;
        fs::create_dir_all(&folder)?;
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
        assert_eq!(finished.ok_or("nothing")?.not_connected.len(), 1);
        fs::rename(&away, world.game().join("moved"))?;
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?.len(), 1, "{way:?}");
        is_over(&world, &format!("{way:?}"))?;
    }
    Ok(())
}

/// Nobody looked into the folder yet, or it was looked into already.
#[test]
fn a_folder_that_gets_another_name_while_finishing_is_found_the_next_time() -> Answer {
    for step in [
        Step::Looking,
        Step::Reading,
        Step::Preparing,
        Step::Changing,
    ] {
        for way in WAYS {
            let case = format!("{step:?} {way:?}");
            let world = stopped(true)?;
            let (from, to) = (world.game().join("folder"), world.game().join("moved"));
            let once = AtomicBool::new(false);
            let moves = |progress: Progress| {
                if progress.step == step && !once.swap(true, Ordering::Relaxed) {
                    // Windows can refuse it while a file in it is open.
                    let _moved = fs::rename(&from, &to);
                }
            };
            let checkpoints = world.open()?;
            // It can stop, because files are not where they were a moment ago.
            let _answer = checkpoints.finish(way, SystemTime::now(), &Work::new(&moves, &|| true));
            checkpoints.finish(way, SystemTime::now(), &quiet())?;
            checkpoints.fetch_from_disks(&quiet())?;
            is_over(&world, &case)?;
        }
    }
    Ok(())
}

/// Nobody can say that it does not come back, except the user.
#[test]
fn a_folder_that_left_the_project_is_told_and_waited_for() -> Answer {
    for (is_on_a_disk, comes_back) in [(false, true), (false, false), (true, true)] {
        let world = stopped(is_on_a_disk)?;
        let (folder, outside) = (world.game().join("folder"), world.path("outside"));
        fs::rename(&folder, &outside)?;
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(Way::Back, SystemTime::now(), &quiet())?;
        let finished = finished.ok_or("nothing to finish")?;
        let told = finished.not_connected.len() + finished.not_found.len();
        assert_eq!((told, finished.given_back.len()), (1, 0));
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        let [waits] = checkpoints
            .waits_for(&quiet())?
            .try_into()
            .map_err(|_all| "not one")?;
        assert_eq!(waits.raw().parent(), Some(Path::new("folder")));
        let nothing = Rule { days: 0, newest: 0 };
        checkpoints.clean_up(nothing, later(), &quiet())?;
        let needed = checkpoints.delete(finished.before, &quiet());
        assert!(matches!(needed, Err(StoreError::StillNeeded(_))));
        if comes_back {
            fs::rename(&outside, world.game().join("back"))?;
            assert_eq!(checkpoints.fetch_from_disks(&quiet())?.len(), 1);
            is_over(&world, "back")?;
        } else {
            checkpoints.stop_waiting(&quiet())?;
            assert_eq!(checkpoints.waits_for(&quiet())?.len(), 0);
        }
        checkpoints.delete(finished.before, &quiet())?;
    }
    Ok(())
}

/// The folders of that try had nothing of the user, and they are gone.
#[test]
fn a_try_that_was_stopped_while_preparing_is_not_waited_for() -> Answer {
    let world = with_a_held_file(HELD)?;
    let checkpoints = world.open()?;
    let prepares = AtomicBool::new(false);
    let see = |progress: Progress| {
        if progress.step == Step::Preparing {
            prepares.store(true, Ordering::Relaxed);
        }
    };
    let on = || !prepares.load(Ordering::Relaxed);
    let stops = checkpoints.finish(Way::On, SystemTime::now(), &Work::new(&see, &on));
    assert!(stops.is_err() && prepares.load(Ordering::Relaxed));
    let finished = checkpoints.finish(Way::On, SystemTime::now(), &quiet())?;
    assert_eq!(finished.ok_or("nothing to finish")?.not_found.len(), 0);
    is_over(&world, "stopped while preparing")
}

/// The checkpoint that has the text is named, although its folder has another name by then.
#[test]
fn a_text_that_was_given_back_is_named_where_it_is_now() -> Answer {
    let world = stopped(false)?;
    let checkpoints = world.open()?;
    let has_given = AtomicBool::new(false);
    let see = |progress: Progress| {
        if progress.step == Step::Looking {
            has_given.store(true, Ordering::Relaxed);
        }
    };
    let on = || !has_given.load(Ordering::Relaxed);
    let stops = checkpoints.finish(Way::On, SystemTime::now(), &Work::new(&see, &on));
    assert!(stops.is_err());
    fs::rename(world.game().join("folder"), world.game().join("other"))?;
    let finished = checkpoints.finish(Way::On, SystemTime::now(), &quiet())?;
    let finished = finished.ok_or("nothing to finish")?;
    let [given] = finished.given_back.as_slice() else {
        return Err(format!("{:?}", finished.given_back).into());
    };
    let id = given.checkpoint.ok_or("no checkpoint")?;
    let text = checkpoints.file(id, given.now.raw(), 99, &quiet())?;
    assert_eq!(text.as_deref(), Some(HELD));
    Ok(())
}

/// The first folder of the project may not be changed, so our folder really lies further down.
#[cfg(unix)]
#[test]
fn a_text_in_a_project_with_a_closed_first_folder_is_found() -> Answer {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;
    for way in WAYS {
        let world = World::new()?;
        for text in ["first", "second"] {
            world.write("folder/a", text)?;
            world.write("folder/z", text)?;
            if text == "first" {
                world.record()?;
            }
        }
        let rights = |mode| fs::set_permissions(world.game(), fs::Permissions::from_mode(mode));
        let mut held = fs::File::options()
            .write(true)
            .open(world.game().join("folder/a"))?;
        rights(0o555)?;
        let ended = crate::stopped::restore_and_end(world.around(), "changing 1");
        rights(0o755)?;
        assert!(!ended?);
        held.write_all(HELD)?;
        fs::rename(world.game().join("folder"), world.game().join("moved"))?;
        let finished = world.open()?.finish(way, SystemTime::now(), &quiet())?;
        assert_eq!(finished.ok_or("nothing")?.given_back.len(), 1, "{way:?}");
        is_over(&world, &format!("{way:?}"))?;
    }
    Ok(())
}

/// What somebody did after the crash is in a later checkpoint than the one before the restore.
#[test]
fn the_answer_names_the_newest_checkpoint_too() -> Answer {
    let world = with_a_held_file(HELD)?;
    world.write("since", "work since the crash")?;
    let checkpoints = world.open()?;
    let finished = checkpoints.finish(Way::Back, SystemTime::now(), &quiet())?;
    let finished = finished.ok_or("nothing to finish")?;
    let newest = checkpoints.list()?.0.first().ok_or("none")?.id;
    assert_eq!(finished.recorded, newest);
    assert_ne!(finished.recorded, finished.before);
    let since = checkpoints.file(finished.recorded, "since".as_ref(), 99, &quiet())?;
    assert_eq!(since.as_deref(), Some(&b"work since the crash"[..]));
    // Without an earlier try both are the same one.
    let to = checkpoints
        .record(asked("one more"), &quiet())?
        .checkpoint
        .id;
    world.write("since", "more")?;
    let restored = checkpoints.restore(to, SystemTime::now(), &quiet())?;
    assert_eq!(restored.recorded, restored.before);
    Ok(())
}
