// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A crash leaves a folder of ours in a folder of the project, and that one gets another name.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use wrensmith_checkpoint::{Progress, Rule, Step, StoreError, Way, Work};
#[cfg(unix)]
use wrensmith_checkpoint::{RestoreError, Restored};

use crate::stopped::{is_somewhere, lies_on_a_disk, with_a_held_file};
use crate::support::{Answer, World, asked, later, quiet, without_hash};

const HELD: &[u8] = b"held text";
const WAYS: [Way; 2] = [Way::On, Way::Back];

/// Leaves a text in a folder of ours in `folder`, as if a disk begins there.
pub(crate) fn stopped(is_on_a_disk: bool) -> Result<World, Box<dyn std::error::Error>> {
    let world = with_a_held_file(HELD)?;
    lies_on_a_disk(&world, "folder")?;
    if !is_on_a_disk {
        // The first folder can belong to the system, and then ours stands further down.
        let note = world.store()?.join("restoring.json");
        let mut text: serde_json::Value = without_hash(&note)?;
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
            checkpoints.stop_waiting(&[waits], &quiet())?;
            assert_eq!(checkpoints.waits_for(&quiet())?.len(), 0);
        }
        checkpoints.delete(finished.before, &quiet())?;
    }
    Ok(())
}

/// Nobody may look into the folder that ours lies in, for a time. Before the end the app says so and changes
/// nothing, and after it the text is waited for.
#[cfg(unix)]
#[test]
fn a_text_in_a_folder_that_is_closed_is_not_forgotten() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    for mode in [0o000, 0o444] {
        for is_on_a_disk in [true, false] {
            let case = format!("{mode:o} {is_on_a_disk}");
            let world = stopped(is_on_a_disk)?;
            let (folder, outside) = (world.game().join("folder"), world.path("outside"));
            let set =
                |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
            let checkpoints = world.open()?;
            let there = world.there()?;
            set(&folder, mode)?;
            let answer = checkpoints.finish(Way::Back, SystemTime::now(), &quiet());
            let is_told =
                |restored: &Restored| restored.not_connected.len() + restored.not_found.len() == 1;
            match &answer {
                Err(RestoreError::NoRights(named)) if named.len() == 1 => {
                    set(&folder, 0o755)?;
                    assert_eq!(world.there()?, there, "{case}");
                    fs::rename(&folder, &outside)?;
                    let finished = checkpoints.finish(Way::Back, SystemTime::now(), &quiet())?;
                    assert!(finished.as_ref().is_some_and(is_told), "{case}");
                }
                // The names can be read, so the rest came back.
                Ok(Some(restored)) if mode == 0o444 && is_told(restored) => {
                    set(&folder, 0o755)?;
                    fs::rename(&folder, &outside)?;
                    fs::create_dir_all(&folder)?;
                }
                _ => return Err(format!("{case}: {answer:?}").into()),
            }
            fs::remove_dir_all(&folder)?;
            fs::rename(&outside, &folder)?;
            set(&folder, mode)?;
            let fetched = checkpoints.fetch_from_disks(&quiet());
            let waits = checkpoints.waits_for(&quiet())?.len();
            set(&folder, 0o755)?;
            assert_eq!((fetched?.len(), waits), (0, 1), "{case}");
            assert_eq!(checkpoints.fetch_from_disks(&quiet())?.len(), 1, "{case}");
            is_over(&world, &case)?;
        }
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

/// Returns our folder in a folder of the project.
fn ours_in(folder: &Path) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let mut found = folder.read_dir()?.flatten().map(|entry| entry.path());
    let ours = found.find(|path| path.to_string_lossy().contains(".wrensmith-restoring-"));
    Ok(ours.ok_or("no folder of ours")?)
}

/// Nobody has to know what our folder is for, so somebody can put a file there.
#[test]
fn a_file_that_somebody_put_in_our_folder_stays() -> Answer {
    for way in WAYS {
        let world = stopped(true)?;
        let ours = ours_in(&world.game().join("folder"))?;
        let own = [
            ("notes.txt", "notes"),
            ("99", "ninety nine"),
            ("more/deep", "deep"),
        ];
        fs::create_dir_all(ours.join("more"))?;
        for (name, text) in own {
            fs::write(ours.join(name), text)?;
        }
        let checkpoints = world.open()?;
        checkpoints.finish(way, SystemTime::now(), &quiet())?;
        assert!(is_somewhere(&world, HELD)?, "{way:?}");
        for (name, text) in own {
            assert_eq!(fs::read_to_string(ours.join(name))?, text, "{way:?}");
        }
        // Everything of ours is gone from it, and nothing waits for it.
        assert_eq!(ours.read_dir()?.count(), own.len());
        assert_eq!(checkpoints.waits_for(&quiet())?.len(), 0);
    }
    Ok(())
}

/// The user saw a list, and gives up only what stood there.
#[test]
fn only_the_folders_that_the_user_saw_are_given_up() -> Answer {
    let world = stopped(true)?;
    let (folder, outside) = (world.game().join("folder"), world.path("outside"));
    fs::rename(&folder, &outside)?;
    let checkpoints = world.open()?;
    checkpoints.finish(Way::Back, SystemTime::now(), &quiet())?;
    let waits = checkpoints.waits_for(&quiet())?;
    assert_eq!(waits.len(), 1);
    let another = Path::new("folder/.wrensmith-restoring-another").to_owned();
    checkpoints.stop_waiting(&[another.into()], &quiet())?;
    assert_eq!(checkpoints.waits_for(&quiet())?, waits);
    checkpoints.stop_waiting(&waits, &quiet())?;
    assert_eq!(checkpoints.waits_for(&quiet())?.len(), 0);
    assert!(!world.store()?.join("waiting.json").exists());
    Ok(())
}

/// Leaves a text on a disk that was away at the end of the restore and is back now.
fn back_after_the_end() -> Result<World, Box<dyn std::error::Error>> {
    let world = stopped(true)?;
    let (folder, away) = (world.game().join("folder"), world.path("away"));
    fs::rename(&folder, &away)?;
    world
        .open()?
        .finish(Way::Back, SystemTime::now(), &quiet())?;
    fs::rename(&away, world.game().join("moved"))?;
    Ok(world)
}

/// Without the note nobody would know the folder, and without the folder the note would wait for ever.
#[cfg(unix)]
#[test]
fn the_note_is_written_before_our_folder_goes() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    let world = back_after_the_end()?;
    let store = world.store()?;
    let rights = |mode| fs::set_permissions(&store, fs::Permissions::from_mode(mode));
    // Nothing is written in the store before the search is over.
    let close = |progress: Progress| {
        if progress.step == Step::Looking {
            let _closed = rights(0o500);
        }
    };
    let checkpoints = world.open()?;
    let fetched = checkpoints.fetch_from_disks(&Work::new(&close, &|| true));
    rights(0o700)?;
    assert!(fetched.is_err());
    ours_in(&world.game().join("moved"))?;
    checkpoints.fetch_from_disks(&quiet())?;
    is_over(&world, "written later")
}

/// The program ended after the folder went and before the last note about it.
#[test]
fn nobody_waits_for_a_folder_that_only_had_to_go() -> Answer {
    for is_gone in [true, false] {
        let world = back_after_the_end()?;
        let note = world.store()?.join("waiting.json");
        let mut text: serde_json::Value = without_hash(&note)?;
        let checkpoints = world.open()?;
        let ours = ours_in(&world.game().join("moved"))?;
        let name = ours
            .file_name()
            .ok_or("no name")?
            .to_string_lossy()
            .into_owned();
        if is_gone {
            assert_eq!(checkpoints.fetch_from_disks(&quiet())?.len(), 1);
        } else {
            fs::write(world.game().join("saved"), HELD)?;
        }
        let folder = text
            .pointer_mut("/0/tries/0/folders/0")
            .ok_or("no folder")?;
        let folder = folder.as_object_mut().ok_or("no object")?;
        folder.insert("path".into(), serde_json::json!(["moved", name]));
        folder.insert("is_done".into(), true.into());
        fs::write(&note, serde_json::to_vec(&text)?)?;
        assert_eq!(checkpoints.waits_for(&quiet())?.len(), 0);
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        assert!(!note.exists() && !ours.exists());
        is_over(&world, "only had to go")?;
    }
    Ok(())
}

/// A search through a whole project takes long, and it happens each time that the project opens.
#[test]
fn the_search_leaves_out_caches_and_holds_nobody_up() -> Answer {
    let world = back_after_the_end()?;
    let checkpoints = world.open()?;
    let target = world.game().join("target");
    fs::create_dir_all(&target)?;
    let tag = "Signature: 8a477f597d28d172789f06886806bc55\n";
    fs::write(target.join("CACHEDIR.TAG"), tag)?;
    fs::rename(world.game().join("moved"), target.join("moved"))?;
    let (looks, waits) = (AtomicBool::new(false), AtomicBool::new(false));
    let see = |progress: Progress| {
        if progress.step == Step::Looking && !looks.swap(true, Ordering::Relaxed) {
            // Another session would wait here for the end of the search.
            let is_free = AtomicBool::new(true);
            let once = |_| is_free.store(false, Ordering::Relaxed);
            let goes_on = || is_free.load(Ordering::Relaxed);
            let other = Work::new(&once, &goes_on);
            waits.store(checkpoints.unfinished(&other).is_err(), Ordering::Relaxed);
        }
    };
    let work = Work::new(&see, &|| true);
    assert_eq!(checkpoints.fetch_from_disks(&work)?, []);
    assert!(looks.load(Ordering::Relaxed), "it tells how far it is");
    assert!(!waits.load(Ordering::Relaxed), "another session waits");
    fs::rename(target.join("moved"), world.game().join("moved"))?;
    assert_eq!(checkpoints.fetch_from_disks(&quiet())?.len(), 1);
    fs::remove_dir_all(target)?;
    is_over(&world, "in a cache")
}
