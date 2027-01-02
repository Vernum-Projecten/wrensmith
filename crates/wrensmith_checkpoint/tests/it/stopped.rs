// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use wrensmith_checkpoint::{Progress, RestoreError, Rule, Step, StoreError, Way, Work};

use crate::support::{Answer, There, World, content, differences, later, link, quiet, seal};

const FOLDER: &str = "WRENSMITH_TEST_FOLDER";
const AT: &str = "WRENSMITH_TEST_AT";

/// The code of a program that restored to the end.
const WHOLE: i32 = 41;
/// The code of one that ended in the middle. A test that fails has 101.
const STOPPED: i32 = 42;

/// Restores the first checkpoint, and ends this program at once at a step, as a crash does. The other
/// tests start it, and otherwise it does nothing.
#[test]
fn a_program_that_ends_in_the_middle() -> Answer {
    let (Ok(folder), Ok(at)) = (std::env::var(FOLDER), std::env::var(AT)) else {
        return Ok(());
    };
    let (step, at) = at.split_once(' ').ok_or("no step")?;
    let step = if step == "changing" {
        Step::Changing
    } else {
        Step::Preparing
    };
    let at: u64 = at.parse()?;
    let world = World::of(folder.into());
    let first = world.open()?.list()?.0.pop().ok_or("no checkpoint")?;
    let count = AtomicU64::new(0);
    let progress = |progress: Progress| {
        if progress.step == step && count.fetch_add(1, Ordering::Relaxed) == at {
            #[expect(
                clippy::exit,
                reason = "nothing may be cleaned up, and an abort leaves a report on macOS"
            )]
            std::process::exit(STOPPED);
        }
    };
    let checkpoints = world.open()?;
    checkpoints.restore(first.id, SystemTime::now(), &Work::new(&progress, &|| true))?;
    #[expect(clippy::exit, reason = "the test that started this waits for the code")]
    std::process::exit(WHOLE);
}

/// Restores in a program that ends at this step. Says whether it came to the end after all.
#[expect(
    clippy::disallowed_types,
    reason = "the test ends a program of its own"
)]
pub(crate) fn restore_and_end(around: &Path, at: &str) -> Result<bool, Box<dyn std::error::Error>> {
    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "stopped::a_program_that_ends_in_the_middle",
            "--nocapture",
        ])
        .env(FOLDER, around)
        .env(AT, at)
        .output()?;
    match output.status.code() {
        Some(WHOLE) => Ok(true),
        Some(STOPPED) => Ok(false),
        _ => Err(format!("{output:?}").into()),
    }
}

/// A project with everything that can change: files that go, come and differ, links and folders.
fn world() -> Result<World, Box<dyn std::error::Error>> {
    let world = World::new()?;
    world.write("changed", "1")?;
    world.write("folder/gone", "1")?;
    world.write("large", vec![1; 400_000])?;
    world.write("becomes a folder", "1")?;
    link("changed".as_ref(), &world.game().join("link"))?;
    world.record()?;
    std::fs::remove_dir_all(world.game().join("folder"))?;
    std::fs::remove_file(world.game().join("link"))?;
    std::fs::remove_file(world.game().join("becomes a folder"))?;
    world.write("changed", "2")?;
    world.write("large", vec![2; 400_000])?;
    world.write("becomes a folder/new", "2")?;
    world.write("new folder/new", "2")?;
    world.write(".env", "KEY=1")?;
    Ok(world)
}

fn without_checkpoint()
-> Result<std::collections::BTreeMap<String, There>, Box<dyn std::error::Error>> {
    world()?.there()
}

/// A disk with FAT cannot exchange two files, so the old one goes aside before the new one comes.
#[test]
fn a_crash_between_the_two_moves_of_a_file_loses_nothing() -> Answer {
    for has_come in [false, true] {
        for (way, expected) in [(Way::On, "old text"), (Way::Back, "text of now")] {
            let world = World::new()?;
            world.write("folder/a", "old text")?;
            world.record()?;
            world.write("folder/a", "text of now")?;
            assert!(!restore_and_end(world.around(), "changing 0")?);
            let mut ours = None;
            let scene = world.game().join("folder/a");
            for entry in world.game().read_dir()? {
                let entry = entry?;
                if entry.file_name().to_string_lossy().starts_with(OURS) {
                    ours = Some(entry.path());
                }
            }
            let ours = ours.ok_or("no folder of ours")?;
            std::fs::rename(&scene, ours.join("0-old"))?;
            if has_come {
                std::fs::rename(ours.join("0"), &scene)?;
            }
            let checkpoints = world.open()?;
            let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
            assert_eq!(finished.ok_or("nothing to finish")?.kept, []);
            let case = format!("{has_come} {way:?}");
            assert_eq!(std::fs::read_to_string(&scene)?, expected, "{case}");
            assert!(!ours.exists(), "{case}");
            assert!(is_recorded(&world, b"text of now")?, "{case}");
        }
    }
    Ok(())
}

/// A crash at every single step, and then both ways.
#[test]
fn a_restore_that_ends_in_the_middle_goes_on_or_back() -> Answer {
    let mut then = world()?;
    let first = then.open()?.list()?.0.pop().ok_or("no checkpoint")?;
    then.restore(first.id)?;
    let old = then.there()?;
    then = world()?;
    let present = then.there()?;
    assert_eq!(
        differences(&present, &without_checkpoint()?),
        Vec::<String>::new()
    );
    let mut unfinished = 0;
    for step in ["preparing", "changing"] {
        for at in 0_u32.. {
            let mut came_to_the_end = false;
            for (way, expected) in [(Way::On, &old), (Way::Back, &present)] {
                let world = world()?;
                came_to_the_end = restore_and_end(world.around(), &format!("{step} {at}"))?;
                if came_to_the_end {
                    break;
                }
                let checkpoints = world.open()?;
                let found = checkpoints.unfinished(&quiet())?;
                let place = format!("{step} {at} {way:?}");
                if step == "preparing" {
                    assert_eq!(found, None, "{place}");
                    assert_eq!(differences(&present, &world.there()?), Vec::<String>::new());
                    continue;
                }
                let found = found.ok_or("it says nothing")?;
                assert_eq!(found.to, first.id);
                unfinished += 1;
                // Nothing else may start from the mixed state.
                let other = checkpoints.restore(first.id, SystemTime::now(), &quiet());
                assert!(matches!(other, Err(RestoreError::Unfinished)), "{place}");
                let needed = checkpoints.delete(found.before, &quiet());
                assert!(matches!(needed, Err(StoreError::StillNeeded(_))), "{place}");
                let nothing = Rule { days: 0, newest: 0 };
                checkpoints.clean_up(nothing, later(), &quiet())?;
                assert_eq!(checkpoints.list()?.0.len(), 2, "{place}");
                // Somebody can work on it before the answer, and that is recorded too.
                world.write("written since then", "3")?;
                let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
                let finished = finished.ok_or("nothing to finish")?;
                assert_eq!(finished.kept, [], "{place}");
                assert_eq!(finished.before, found.before, "{place}");
                let differ = differences(expected, &world.there()?);
                assert_eq!(differ, Vec::<String>::new(), "{place}");
                assert_eq!(checkpoints.unfinished(&quiet())?, None, "{place}");
                let (list, _) = checkpoints.list()?;
                let newest = list.first().ok_or("no checkpoint")?;
                let written =
                    checkpoints.file(newest.id, "written since then".as_ref(), 9, &quiet())?;
                assert_eq!(written.as_deref(), Some(&b"3"[..]), "{place}");
            }
            if came_to_the_end {
                break;
            }
        }
    }
    assert!(unfinished > 10, "{unfinished}");
    Ok(())
}

/// The program can also end while it finishes. The way back still leads to the first state.
#[test]
fn finishing_can_be_interrupted_too() -> Answer {
    let world = world()?;
    let present = world.there()?;
    assert!(!restore_and_end(world.around(), "changing 3")?);
    let checkpoints = world.open()?;
    let found = checkpoints.unfinished(&quiet())?.ok_or("it says nothing")?;
    let count = AtomicU64::new(0);
    let goes_on = || count.fetch_add(1, Ordering::Relaxed) < 20;
    let work = Work::new(&|_| {}, &goes_on);
    let stopped = checkpoints.finish(Way::On, SystemTime::now(), &work);
    let is_stopped = matches!(stopped, Err(RestoreError::Before(StoreError::Stopped)));
    assert!(is_stopped, "{stopped:?}");
    assert_eq!(checkpoints.unfinished(&quiet())?, Some(found));
    checkpoints.finish(Way::Back, SystemTime::now(), &quiet())?;
    assert_eq!(differences(&present, &world.there()?), Vec::<String>::new());
    Ok(())
}

/// A program has a file open that moved to our folder, the computer goes out in that moment, and only
/// then comes the last write. A crash of the app alone is enough for that.
#[test]
fn a_file_that_a_crash_left_in_our_folder_comes_back() -> Answer {
    use std::io::Write as _;
    for way in [Way::On, Way::Back] {
        let world = World::new()?;
        for name in ["a", "folder/gone", "z"] {
            world.write(name, "1")?;
        }
        world.record()?;
        for name in ["a", "folder/new", "z"] {
            world.write(name, "2")?;
        }
        let open = |name: &str| {
            let path = world.game().join(name);
            std::fs::File::options().append(true).open(path)
        };
        let files = [("a", open("a")?), ("folder/new", open("folder/new")?)];
        assert!(!restore_and_end(world.around(), "changing 2")?);
        for (name, mut file) in files {
            assert_ne!(
                std::fs::read(world.game().join(name)).ok(),
                Some(b"2".to_vec())
            );
            file.write_all(b" and more")?;
        }
        // Somebody works in the place by now, and that counts as well.
        world.write("a", "3")?;
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
        // Nobody would look for it otherwise.
        let mut told = Vec::new();
        for one in finished.ok_or("nothing to finish")?.given_back {
            let made = one.checkpoint.ok_or("no checkpoint")?;
            let text = checkpoints.file(made, one.now.raw(), 99, &quiet())?;
            assert_eq!(text.as_deref(), Some(&b"2 and more"[..]), "{way:?}");
            told.push((one.file.to_string(), one.now.to_string()));
        }
        told.sort();
        let new = Path::new("folder").join("new").display().to_string();
        let expected = [("a".to_owned(), "a 1".to_owned()), (new.clone(), new)];
        assert_eq!(told, expected, "{way:?}");
        let mut found = Vec::new();
        for one in checkpoints.list()?.0 {
            // Somebody wrote to `a` in the meantime, so the other one has a free name.
            for name in ["a", "a 1", "folder/new"] {
                found.extend(checkpoints.file(one.id, name.as_ref(), 99, &quiet())?);
            }
        }
        for needed in [&b"2 and more"[..], b"3", b"2", b"1"] {
            assert!(found.iter().any(|one| one == needed), "{way:?}: {needed:?}");
        }
        assert_eq!(found.iter().filter(|one| *one == b"2 and more").count(), 2);
        let state = if way == Way::On { b"1" } else { b"2" };
        assert_eq!(std::fs::read(world.game().join("a"))?, state);
    }
    Ok(())
}

/// A program that had `folder/a` open when the app ended, and wrote to it afterwards.
pub(crate) fn with_a_held_file(held: &[u8]) -> Result<World, Box<dyn std::error::Error>> {
    use std::io::Write as _;
    let world = World::new()?;
    for text in ["first", "second"] {
        world.write("folder/a", text)?;
        world.write("z", text)?;
        if text == "first" {
            world.record()?;
        }
    }
    let path = world.game().join("folder/a");
    let mut file = std::fs::File::options().write(true).open(path)?;
    assert!(!restore_and_end(world.around(), "changing 1")?);
    file.write_all(held)?;
    Ok(world)
}

/// Says whether a text is in a file of the project or of a checkpoint.
pub(crate) fn is_somewhere(world: &World, text: &[u8]) -> Result<bool, Box<dyn std::error::Error>> {
    let has = |bytes: &[u8]| bytes.windows(text.len()).any(|part| part == text);
    let there = world.there()?;
    if there
        .values()
        .any(|one| matches!(one, There::File(bytes, _) if has(bytes)))
    {
        return Ok(true);
    }
    is_recorded(world, text)
}

fn is_recorded(world: &World, text: &[u8]) -> Result<bool, Box<dyn std::error::Error>> {
    let has = |bytes: &[u8]| bytes.windows(text.len()).any(|part| part == text);
    let checkpoints = world.open()?;
    for one in checkpoints.list()?.0 {
        let folders = ["folder", "moved", "other", "deep/other", "back", ""];
        let names =
            folders.map(|folder| ["a", "a 1", "a 2"].map(|name| Path::new(folder).join(name)));
        for name in names.iter().flatten() {
            let file = checkpoints.file(one.id, name, 1_000_000, &quiet());
            // One that the disk damaged is no copy.
            if matches!(&file, Ok(Some(bytes)) if has(bytes)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// What somebody wrote since the crash can be left out of every checkpoint.
#[test]
fn finishing_deletes_nothing_that_was_written_since_the_crash() -> Answer {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Since {
        WhileItReads,
        Closed,
        Damaged,
        Repository,
        Folder,
    }
    let (held, since) = (b"held text", b"written since");
    for what in [
        Since::WhileItReads,
        Since::Closed,
        Since::Damaged,
        Since::Repository,
        Since::Folder,
    ] {
        for way in [Way::On, Way::Back] {
            let world = with_a_held_file(held)?;
            let path = world.game().join("folder/a");
            if what == Since::Folder {
                std::fs::remove_file(&path)?;
                world.write("folder/a/inside", since)?;
            } else {
                world.write("folder/a", since)?;
            }
            match what {
                #[cfg(unix)]
                Since::Closed => {
                    use std::os::unix::fs::PermissionsExt as _;
                    let closed = std::fs::Permissions::from_mode(0o000);
                    std::fs::set_permissions(&path, closed)?;
                }
                Since::Damaged => {
                    world.record()?;
                    assert_eq!(crate::repair::damage(&world, since)?, 1);
                }
                Since::Repository => {
                    world.write("folder/.git/HEAD", "ref: refs/heads/main\n")?;
                }
                _ => {}
            }
            let late = b"written while it reads";
            let once = std::sync::atomic::AtomicBool::new(false);
            let progress = |progress: Progress| {
                let is_last =
                    progress.step == Step::Reading && Some(progress.done) == progress.total;
                if what == Since::WhileItReads && is_last && !once.swap(true, Ordering::Relaxed) {
                    let _written = std::fs::write(&path, late);
                }
            };
            let checkpoints = world.open()?;
            let work = Work::new(&progress, &|| true);
            checkpoints.finish(way, SystemTime::now(), &work)?;
            #[cfg(unix)]
            if what == Since::Closed {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
            }
            if what == Since::WhileItReads {
                assert!(once.load(Ordering::Relaxed));
                assert!(is_somewhere(&world, late)?, "{way:?}: late");
            } else if what == Since::Folder {
                let newest = checkpoints
                    .list()?
                    .0
                    .first()
                    .map(|one| one.id)
                    .ok_or("none")?;
                let inside = "folder/a/inside".as_ref();
                let file = checkpoints.file(newest, inside, 99, &quiet())?;
                assert_eq!(file.as_deref(), Some(&since[..]), "{way:?}");
            } else {
                assert!(is_somewhere(&world, since)?, "{what:?} {way:?}: since");
            }
            assert!(is_somewhere(&world, held)?, "{what:?} {way:?}: held");
            if what == Since::Repository {
                assert_eq!(std::fs::read(&path)?, since);
                assert_eq!(world.game().join("folder").read_dir()?.count(), 2);
            }
            assert_eq!(checkpoints.unfinished(&quiet())?, None);
        }
    }
    Ok(())
}

/// How our folders in a project begin.
const OURS: &str = ".wrensmith-restoring-";

/// Moves our folder to another place in the project, as if a disk began there, and tells the note.
pub(crate) fn lies_on_a_disk(world: &World, disk: &str) -> Answer {
    use wrensmith_project::ProjectRoot;
    use wrensmith_project::trust::Marks;
    let names = world.game().read_dir()?.flatten();
    let mut names = names.map(|entry| entry.file_name().to_string_lossy().into_owned());
    let ours = names.find(|name| name.starts_with(OURS));
    let ours = ours.ok_or("no folder of ours")?;
    let place = world.game().join(disk);
    std::fs::rename(world.game().join(&ours), place.join(&ours))?;
    let note = world.store()?.join("restoring.json");
    let mut text: serde_json::Value = content(&note)?;
    let mark = Marks::of(&ProjectRoot::open(&place)?).folder;
    let folder = serde_json::json!({
        "path": [disk, ours],
        "disk": { "at": [disk], "mark": mark },
        "is_done": false,
    });
    *text.pointer_mut("/tries/0/folders").ok_or("no folders")? = serde_json::json!([folder]);
    seal(&note, &text)
}

/// No step may look for `b/c` below a file, and none may leave the project half done.
#[test]
fn a_file_and_a_folder_with_one_name_change_places() -> Answer {
    for (then, now) in [("b/c", "b"), ("b", "b/c")] {
        for way in [Way::On, Way::Back] {
            for at in 0..4 {
                let world = World::new()?;
                world.write("a", "then")?;
                world.write(then, "then")?;
                world.record()?;
                let before = world.there()?;
                let b = world.game().join("b");
                std::fs::remove_file(&b).or_else(|_| std::fs::remove_dir_all(&b))?;
                world.write("a", "now")?;
                world.write(now, "now")?;
                let after = world.there()?;
                let has_ended = restore_and_end(world.around(), &format!("changing {at}"))?;
                let checkpoints = world.open()?;
                let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
                let goes_back = way == Way::Back && !has_ended;
                assert!(has_ended || finished.is_some(), "{now} {way:?} {at}");
                let expected = if goes_back { after } else { before };
                assert_eq!(world.there()?, expected, "{now} {way:?} {at}");
                assert_eq!(checkpoints.unfinished(&quiet())?, None);
            }
        }
    }
    Ok(())
}

/// Nobody can wait for ever for a disk, so the restore ends without it.
#[test]
fn a_text_on_a_disk_that_is_not_connected_comes_back_with_it() -> Answer {
    for (way, has_mark) in [
        (Way::On, true),
        (Way::Back, true),
        // It is told as a disk also when it says too little about itself, as one with FAT.
        (Way::Back, false),
    ] {
        let held = b"held text";
        let world = with_a_held_file(held)?;
        lies_on_a_disk(&world, "folder")?;
        if !has_mark {
            crate::never_lost::forget_mark(&world)?;
        }
        let (disk, away) = (world.game().join("folder"), world.path("away"));
        std::fs::rename(&disk, &away)?;
        std::fs::create_dir_all(&disk)?;
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
        let finished = finished.ok_or("nothing to finish")?;
        let places = finished.not_connected.iter().map(ToString::to_string);
        assert_eq!(places.collect::<Vec<_>>(), ["folder"], "{way:?}");
        assert_eq!(checkpoints.unfinished(&quiet())?, None);
        // Nothing changes as long as it is away, and nothing goes that it needs.
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        let nothing = Rule { days: 0, newest: 0 };
        checkpoints.clean_up(nothing, later(), &quiet())?;
        let needed = checkpoints.delete(finished.before, &quiet());
        assert!(matches!(needed, Err(StoreError::StillNeeded(_))));
        std::fs::remove_dir_all(&disk)?;
        std::fs::rename(&away, &disk)?;
        let back = checkpoints.fetch_from_disks(&quiet())?;
        let [one] = back.as_slice() else {
            return Err(format!("{way:?}: {back:?}").into());
        };
        assert_eq!(*one.file.raw(), Path::new("folder").join("a"));
        assert_eq!(std::fs::read(world.game().join(one.now.raw()))?, held);
        for entry in disk.read_dir()? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            assert!(!name.starts_with(OURS), "{name}");
        }
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        checkpoints.delete(finished.before, &quiet())?;
    }
    Ok(())
}

/// Nobody may write to the disk that comes back, or look into it. The app forgets nothing there.
#[cfg(unix)]
#[test]
fn a_text_on_a_disk_that_comes_back_closed_is_not_forgotten() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    let held = b"held text";
    for mode in [0o000, 0o444, 0o555] {
        for way in [Way::On, Way::Back] {
            let world = with_a_held_file(held)?;
            lies_on_a_disk(&world, "folder")?;
            let (disk, away) = (world.game().join("folder"), world.path("away"));
            std::fs::rename(&disk, &away)?;
            std::fs::create_dir_all(&disk)?;
            let checkpoints = world.open()?;
            checkpoints.finish(way, SystemTime::now(), &quiet())?;
            std::fs::remove_dir_all(&disk)?;
            std::fs::rename(&away, &disk)?;
            let set = |mode| std::fs::set_permissions(&disk, std::fs::Permissions::from_mode(mode));
            set(mode)?;
            let answer = checkpoints.fetch_from_disks(&quiet());
            set(0o700)?;
            let mut back = answer.unwrap_or_default();
            back.extend(checkpoints.fetch_from_disks(&quiet())?);
            let [one] = back.as_slice() else {
                return Err(format!("{mode:o} {way:?}: {back:?}").into());
            };
            assert_eq!(std::fs::read(world.game().join(one.now.raw()))?, held);
        }
    }
    Ok(())
}

/// Puts the disk in its place again, when it is not there yet. Windows can refuse it for a moment.
fn connect(world: &World, disk: &Path, away: &Path) {
    if away.exists() {
        let without = world.path("without");
        let _made_room = std::fs::rename(disk, without);
        let _connected = std::fs::rename(away, disk);
    }
}

/// Somebody can connect the disk at any moment, also after we looked for it.
#[test]
fn a_text_on_a_disk_that_comes_back_while_finishing_is_not_lost() -> Answer {
    let steps = [
        Step::Looking,
        Step::Reading,
        Step::Checking,
        Step::Preparing,
        Step::Changing,
    ];
    for (step, way) in steps
        .into_iter()
        .flat_map(|step| [(step, Way::On), (step, Way::Back)])
    {
        let held = b"held text";
        let world = with_a_held_file(held)?;
        lies_on_a_disk(&world, "folder")?;
        let (disk, away) = (world.game().join("folder"), world.path("away"));
        std::fs::rename(&disk, &away)?;
        std::fs::create_dir_all(&disk)?;
        let connect = || connect(&world, &disk, &away);
        let progress = |progress: Progress| {
            if progress.step == step {
                connect();
            }
        };
        let checkpoints = world.open()?;
        let work = Work::new(&progress, &|| true);
        let finished = checkpoints.finish(way, SystemTime::now(), &work);
        // Without a file that goes, one step has nothing to say.
        assert!(!away.exists() || step == Step::Checking || cfg!(windows));
        connect();
        assert!(!away.exists(), "{step:?} {way:?}");
        if finished.is_err() {
            // The folder is another one all at once, so it can stop. The next try finds the text.
            checkpoints.finish(way, SystemTime::now(), &quiet())?;
        }
        checkpoints.fetch_from_disks(&quiet())?;
        assert!(
            is_in_the_project_or_recorded(&world, held)?,
            "{step:?} {way:?}"
        );
        if let Ok(finished) = finished {
            let finished = finished.ok_or("nothing to finish")?;
            let places = finished.not_connected.iter().map(ToString::to_string);
            // The search looks everywhere before anything else does, so it finds the disk at once.
            let (away, given) = if step == Step::Looking {
                (vec![], 1)
            } else {
                (vec!["folder".to_owned()], 0)
            };
            assert_eq!(places.collect::<Vec<_>>(), away, "{step:?} {way:?}");
            assert_eq!(finished.given_back.len(), given, "{step:?} {way:?}");
        }
        assert_eq!(checkpoints.unfinished(&quiet())?, None);
    }
    Ok(())
}

/// The same while a disk is fetched from: it is away when we look, and there when we clean up.
#[test]
fn a_disk_that_comes_back_while_fetching_is_looked_at_the_next_time() -> Answer {
    // So often it asks whether to go on, and one of these is between the look and the cleaning.
    for moment in 0..20 {
        let held = b"held text";
        let world = with_a_held_file(held)?;
        lies_on_a_disk(&world, "folder")?;
        let (disk, away) = (world.game().join("folder"), world.path("away"));
        std::fs::rename(&disk, &away)?;
        std::fs::create_dir_all(&disk)?;
        let checkpoints = world.open()?;
        checkpoints.finish(Way::Back, SystemTime::now(), &quiet())?;
        // A second folder of ours, which is there, so that there is something to look at.
        let waiting = world.store()?.join("waiting.json");
        let mut text: serde_json::Value = content(&waiting)?;
        let folders = text.pointer_mut("/0/tries/0/folders").ok_or("no folders")?;
        let folders = folders.as_array_mut().ok_or("no list")?;
        let ours = format!("{OURS}second");
        folders.push(serde_json::json!({ "path": [ours], "disk": null, "is_done": false }));
        seal(&waiting, &text)?;
        world.write(&format!("{ours}/0-old"), "text of its own")?;
        let asked = AtomicU64::new(0);
        let goes_on = || {
            if asked.fetch_add(1, Ordering::Relaxed) == moment {
                connect(&world, &disk, &away);
            }
            true
        };
        checkpoints.fetch_from_disks(&Work::new(&|_| {}, &goes_on))?;
        if away.exists() {
            assert!(moment > 0, "it never asked");
            break;
        }
        checkpoints.fetch_from_disks(&quiet())?;
        assert!(is_in_the_project_or_recorded(&world, held)?, "{moment}");
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
    }
    Ok(())
}

/// The same as [`is_somewhere`], and our own folders do not count, because nobody finds it there.
fn is_in_the_project_or_recorded(
    world: &World,
    text: &[u8],
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut there = world.there()?;
    there.retain(|name, _| !name.contains(OURS));
    let has = |bytes: &[u8]| bytes.windows(text.len()).any(|part| part == text);
    let mut there = there.values();
    Ok(
        there.any(|one| matches!(one, There::File(bytes, _) if has(bytes)))
            || is_recorded(world, text)?,
    )
}

/// The program still has the file open while the restore finishes, and writes only then.
#[test]
fn what_is_written_to_a_held_file_while_finishing_is_not_lost() -> Answer {
    use std::io::Write as _;
    for way in [Way::On, Way::Back] {
        let world = World::new()?;
        world.write("a", "1")?;
        world.write("z", "1")?;
        world.record()?;
        world.write("a", "2")?;
        world.write("z", "2")?;
        let file = std::fs::File::options()
            .append(true)
            .open(world.game().join("a"))?;
        assert!(!restore_and_end(world.around(), "changing 1")?);
        let file = std::sync::Mutex::new(Some(file));
        let progress = |progress: Progress| {
            if progress.step == Step::Changing
                && let Ok(mut file) = file.lock()
                && let Some(mut file) = file.take()
            {
                let _written = file.write_all(b" and more");
            }
        };
        let work = Work::new(&progress, &|| true);
        let finished = world.open()?.finish(way, SystemTime::now(), &work)?;
        let finished = finished.ok_or("nothing to finish")?;
        let kept: Vec<_> = finished
            .kept
            .iter()
            .map(|(path, _)| path.to_string())
            .collect();
        assert_eq!(kept, ["a 1"], "{way:?}");
        assert_eq!(std::fs::read(world.game().join("a 1"))?, b"2 and more");
        assert_eq!(world.game().read_dir()?.count(), 3);
    }
    Ok(())
}

#[test]
fn stopping_before_the_change_leaves_the_project_as_it_is() -> Answer {
    let world = world()?;
    let present = world.there()?;
    let checkpoints = world.open()?;
    let first = checkpoints.list()?.0.pop().ok_or("no checkpoint")?;
    let is_preparing = std::sync::atomic::AtomicBool::new(false);
    let progress = |progress: Progress| {
        if progress.step == Step::Preparing && progress.done == 2 {
            is_preparing.store(true, Ordering::Relaxed);
        }
    };
    let goes_on = || !is_preparing.load(Ordering::Relaxed);
    let stopped = checkpoints.restore(first.id, SystemTime::now(), &Work::new(&progress, &goes_on));
    let is_stopped = matches!(stopped, Err(RestoreError::Before(StoreError::Stopped)));
    assert!(is_stopped, "{stopped:?}");
    assert_eq!(differences(&present, &world.there()?), Vec::<String>::new());
    assert_eq!(checkpoints.unfinished(&quiet())?, None);
    Ok(())
}

/// Something that changes after the present state was recorded would be lost.
#[test]
fn what_changes_while_a_restore_runs_stays() -> Answer {
    use wrensmith_checkpoint::WhyKept;
    let world = world()?;
    let checkpoints = world.open()?;
    let first = checkpoints.list()?.0.pop().ok_or("no checkpoint")?;
    let game = world.game();
    let progress = |progress: Progress| {
        if progress.step == Step::Preparing && progress.done == 1 {
            for name in ["changed", "new folder/new"] {
                let _written = std::fs::write(game.join(name), "written by an agent");
            }
        }
    };
    let work = Work::new(&progress, &|| true);
    let restored = checkpoints.restore(first.id, SystemTime::now(), &work)?;
    for name in ["changed", "new folder/new"] {
        assert_eq!(std::fs::read(game.join(name))?, b"written by an agent");
    }
    assert_eq!(restored.kept.len(), 2, "{restored:?}");
    assert!(
        restored
            .kept
            .iter()
            .all(|(_, why)| *why == WhyKept::ChangedMeanwhile)
    );
    Ok(())
}

/// When the system refuses a step, the project is mixed and says so. The user can go back.
#[cfg(unix)]
#[test]
fn a_step_that_fails_can_be_undone() -> Answer {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt as _;
    let world = World::new()?;
    world.write("a", "1")?;
    world.write("closed/b", "1")?;
    let made = world.record()?;
    world.write("a", "2")?;
    std::fs::remove_file(world.game().join("closed/b"))?;
    let present = world.there()?;
    let closed = world.game().join("closed");
    // Somebody closes the folder in the middle, after everything was tried.
    let progress = |progress: Progress| {
        if progress.step == Step::Changing && progress.done == 1 {
            let _closed = set_permissions(&closed, Permissions::from_mode(0o000));
        }
    };
    let checkpoints = world.open()?;
    let halted = checkpoints.restore(made.id, SystemTime::now(), &Work::new(&progress, &|| true));
    set_permissions(&closed, Permissions::from_mode(0o755))?;
    let path = match &halted {
        Err(RestoreError::Halted { path, .. }) => path,
        // The administrator writes everywhere.
        Ok(_) => return Ok(()),
        Err(_) => return Err(format!("{halted:?}").into()),
    };
    assert_eq!(path.to_string(), "closed/b");
    assert_eq!(std::fs::read(world.game().join("a"))?, b"1");
    checkpoints.finish(Way::Back, SystemTime::now(), &quiet())?;
    assert_eq!(differences(&present, &world.there()?), Vec::<String>::new());
    Ok(())
}
