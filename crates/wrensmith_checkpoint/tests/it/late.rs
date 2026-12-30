// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io::{Seek as _, SeekFrom, Write as _};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use wrensmith_checkpoint::{Progress, Step, StoreError, Why, WhyKept, Work};

use crate::support::{Answer, World, asked, link, quiet};

/// Writes as many bytes as before, and gives the file its old time again.
fn change_hidden(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let time = path.metadata()?.modified()?;
    fs::write(path, text)?;
    fs::File::options()
        .write(true)
        .open(path)?
        .set_modified(time)
}

/// On Windows, and on a FAT disk, the system does not show such a change.
#[test]
fn a_change_that_does_not_show_is_not_lost() -> Answer {
    let world = World::new()?;
    world.write("replaced", "11")?;
    let made = world.record()?;
    world.write("replaced", "22")?;
    world.write("removed", "22")?;
    let checkpoints = world.open()?;
    checkpoints.record(asked("two"), &quiet())?;
    // Before the restore, so its record has to notice it.
    for name in ["replaced", "removed"] {
        change_hidden(&world.game().join(name), "33")?;
    }
    let restored = checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
    assert_eq!(fs::read(world.game().join("replaced"))?, b"11");
    for name in ["replaced", "removed"] {
        let file = checkpoints.file(restored.before, name.as_ref(), 9, &quiet())?;
        assert_eq!(file.as_deref(), Some(&b"33"[..]), "{name}");
    }
    checkpoints.restore(restored.before, SystemTime::now(), &quiet())?;
    // And while it runs, after everything was compared.
    let game = world.game();
    let progress = |progress: Progress| {
        if progress.step == Step::Preparing {
            for name in ["replaced", "removed"] {
                let _changed = change_hidden(&game.join(name), "44");
            }
        }
    };
    let work = Work::new(&progress, &|| true);
    let restored = checkpoints.restore(made.id, SystemTime::now(), &work)?;
    for name in ["replaced", "removed"] {
        assert_eq!(fs::read(world.game().join(name))?, b"44", "{name}");
    }
    assert!(restored.written.is_empty() && restored.removed.is_empty());
    let whys: Vec<_> = restored.kept.iter().map(|(_, why)| *why).collect();
    assert_eq!(whys, [WhyKept::ChangedMeanwhile; 2]);
    Ok(())
}

/// A program keeps a file open, and writes to it after the file moved out of its place.
#[test]
fn what_is_written_to_an_open_file_is_not_lost() -> Answer {
    let world = World::new()?;
    world.write("a", "11")?;
    world.write("y", "1")?;
    world.write("z", "1")?;
    let made = world.record()?;
    for name in ["a", "a removed one", "y", "z"] {
        world.write(name, "22")?;
    }
    let open = |name: &str| {
        fs::File::options()
            .write(true)
            .open(world.game().join(name))
    };
    let files = Mutex::new(vec![open("a")?, open("a removed one")?]);
    let progress = |progress: Progress| {
        // Both have moved when the last file begins.
        if progress.step == Step::Changing
            && progress.total == Some(progress.done)
            && let Ok(mut files) = files.lock()
        {
            for mut file in files.drain(..) {
                let _written = file
                    .seek(SeekFrom::Start(0))
                    .and_then(|_| file.write_all(b"written late"));
            }
        }
    };
    let work = Work::new(&progress, &|| true);
    let restored = world.open()?.restore(made.id, SystemTime::now(), &work)?;
    for name in ["a", "a removed one"] {
        let now = fs::read(world.game().join(name))?;
        assert_eq!(now, b"written late", "{name}");
    }
    assert_eq!(fs::read(world.game().join("z"))?, b"1");
    assert_eq!(restored.kept.len(), 2, "{restored:?}");
    Ok(())
}

/// The folder becomes a link to another one after everything was looked at.
#[test]
fn a_restore_goes_through_no_link_that_comes_late() -> Answer {
    let world = World::new()?;
    fs::create_dir_all(world.path("elsewhere"))?;
    // The same content, so only the way there tells the difference.
    for name in ["replaced", "removed"] {
        fs::write(world.path("elsewhere").join(name), "2")?;
    }
    world.write("folder/replaced", "1")?;
    world.write("folder/deleted", "1")?;
    let made = world.record()?;
    world.write("folder/replaced", "2")?;
    world.write("folder/removed", "2")?;
    fs::remove_file(world.game().join("folder/deleted"))?;
    let (folder, away) = (world.game().join("folder"), world.path("away"));
    let once = AtomicBool::new(false);
    let progress = |progress: Progress| {
        if progress.step == Step::Preparing && !once.swap(true, Ordering::Relaxed) {
            let _moved = fs::rename(&folder, &away);
            let _linked = link(&world.path("elsewhere"), &folder);
        }
    };
    let work = Work::new(&progress, &|| true);
    let restored = world.open()?.restore(made.id, SystemTime::now(), &work)?;
    for name in ["replaced", "removed"] {
        assert_eq!(
            fs::read(world.path("elsewhere").join(name))?,
            b"2",
            "{name}"
        );
    }
    assert!(!world.path("elsewhere/deleted").exists());
    assert_eq!(restored.kept.len(), 3, "{restored:?}");
    Ok(())
}

/// Its rights were about to change, and somebody deletes it.
#[cfg(unix)]
#[test]
fn a_folder_that_goes_while_a_restore_begins_does_not_stop_it() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    let world = World::new()?;
    world.write("a", "1")?;
    let folder = world.game().join("folder");
    fs::create_dir_all(&folder)?;
    let made = world.record()?;
    world.write("a", "2")?;
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))?;
    let progress = |progress: Progress| {
        if progress.step == Step::Checking {
            let _removed = fs::remove_dir(&folder);
        }
    };
    let work = Work::new(&progress, &|| true);
    world.open()?.restore(made.id, SystemTime::now(), &work)?;
    assert_eq!(fs::read(world.game().join("a"))?, b"1");
    assert!(!folder.exists());
    Ok(())
}

/// Everything in it looks deleted when somebody moves the project away.
#[test]
fn a_project_that_goes_away_gives_no_checkpoint() -> Answer {
    let world = World::new()?;
    for number in 0..100 {
        world.write(&format!("{number:03}"), format!("{number}"))?;
    }
    let (game, away) = (world.game(), world.path("away"));
    let checkpoints = world.open()?;
    // Windows moves no folder in which a file is open, so nobody can do so while we read.
    let reading = cfg!(unix).then_some(Step::Reading);
    for (step, is_replaced) in [
        (Some(Step::Looking), false),
        (Some(Step::Looking), true),
        (reading, false),
    ] {
        let Some(step) = step else { continue };
        let progress = |progress: Progress| {
            if progress.step == step && progress.done == 10 {
                let _moved = fs::rename(&game, &away);
                if is_replaced {
                    let _made = fs::create_dir_all(&game);
                }
            }
        };
        let work = Work::new(&progress, &|| true);
        let made = checkpoints.record(asked("one"), &work);
        assert!(matches!(made, Err(StoreError::ProjectMoved)), "{made:?}");
        assert_eq!(checkpoints.list()?.0, []);
        if is_replaced {
            fs::remove_dir(&game)?;
        }
        fs::rename(&away, &game)?;
    }
    assert_eq!(
        checkpoints.record(asked("two"), &quiet())?.checkpoint.files,
        100
    );
    Ok(())
}

#[test]
fn what_vanishes_while_it_is_read_is_told() -> Answer {
    let world = World::new()?;
    for number in 0..300 {
        world.write(&format!("{number:03}"), format!("{number}"))?;
    }
    let last = world.game().join("299");
    let progress = |progress: Progress| {
        if progress.step == Step::Reading && progress.done == 1 {
            let _removed = fs::remove_file(&last);
        }
    };
    let checkpoints = world.open()?;
    let made = checkpoints
        .record(asked("one"), &Work::new(&progress, &|| true))?
        .checkpoint;
    let left_out = checkpoints.left_out(made.id, &quiet())?;
    let found: Vec<_> = left_out
        .iter()
        .map(|one| (one.path.to_string(), one.why))
        .collect();
    assert_eq!(found, [("299".to_owned(), Why::Vanished)]);
    Ok(())
}

/// A mix of two states that the file never had would look like a whole file.
#[test]
fn a_file_that_keeps_changing_is_whole_or_left_out() -> Answer {
    const HALF: usize = 100_000;
    let world = World::new()?;
    world.write("scene", vec![0; HALF * 2])?;
    let stop = AtomicBool::new(false);
    let path = world.game().join("scene");
    let write = || -> std::io::Result<()> {
        let mut file = fs::File::options().write(true).open(&path)?;
        let mut state = 0_u8;
        while !stop.load(Ordering::Relaxed) {
            state = state.wrapping_add(1);
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&vec![state; HALF])?;
            file.write_all(&vec![state; HALF])?;
        }
        Ok(())
    };
    let look = || -> Result<(), String> {
        let text = |error: &dyn std::fmt::Display| error.to_string();
        let checkpoints = world.open().map_err(|error| text(&error))?;
        for _ in 0..8 {
            let new = wrensmith_checkpoint::NewCheckpoint {
                now: SystemTime::now(),
                ..asked("one")
            };
            let made = checkpoints.record(new, &quiet());
            let made = made.map_err(|error| text(&error))?.checkpoint;
            let file = checkpoints.file(made.id, "scene".as_ref(), 1_000_000, &quiet());
            if let Some(mut bytes) = file.map_err(|error| text(&error))? {
                bytes.dedup();
                // The writer can pause between two pieces. Then the file really begins with the new state
                // and ends with the one before. Any other mix was never on the disk.
                let was_there = match bytes[..] {
                    [_] => true,
                    [new, old] => new == old.wrapping_add(1),
                    _ => false,
                };
                if !was_there {
                    return Err(format!("{bytes:?} was never there"));
                }
                continue;
            }
            let left_out = checkpoints.left_out(made.id, &quiet());
            let left_out = left_out.map_err(|error| text(&error))?;
            if !left_out.iter().any(|one| one.why == Why::KeepsChanging) {
                return Err(format!("{left_out:?}"));
            }
        }
        Ok(())
    };
    let (told, written) = std::thread::scope(|scope| {
        let writer = scope.spawn(write);
        let told = look();
        stop.store(true, Ordering::Relaxed);
        (told, writer.join())
    });
    written.map_err(|_panic| "the writer ended")??;
    told?;
    // It stands still by now.
    let made = world.record()?;
    assert_eq!((made.files, made.left_out), (1, 0));
    Ok(())
}

/// Here it changes after each time that it was read, so it never stands still. It stands for a program that
/// saves all the time, and each time as a whole beside the file, so no state of it is there twice.
#[test]
fn a_file_that_never_stands_still_is_told() -> Answer {
    let world = World::new()?;
    world.write("log", "0")?;
    let checkpoints = world.open()?;
    let path = world.game().join("log");
    let count = std::sync::atomic::AtomicU64::new(0);
    let goes_on = || {
        // Several threads ask, so each one saves in a place of its own.
        let count = count.fetch_add(1, Ordering::Relaxed);
        let beside = world.path(&format!("log {count}"));
        fs::write(&beside, format!("{count}")).is_ok() && fs::rename(beside, &path).is_ok()
    };
    let new = wrensmith_checkpoint::NewCheckpoint {
        now: SystemTime::now(),
        ..asked("one")
    };
    let made = checkpoints
        .record(new, &Work::new(&|_| {}, &goes_on))?
        .checkpoint;
    let left_out = checkpoints.left_out(made.id, &quiet())?;
    let whys: Vec<_> = left_out.iter().map(|one| one.why).collect();
    assert_eq!((made.files, whys), (0, vec![Why::KeepsChanging]));
    // A restore cannot bring it back, and leaves it alone.
    let restored = world.restore(made.id)?;
    assert!(restored.removed.is_empty(), "{restored:?}");
    assert!(path.exists());
    Ok(())
}

/// Many programs empty a file before they write it, and both looks at a fresh file can fall in between.
#[test]
fn a_file_that_is_empty_while_it_is_saved_is_not_recorded_empty() -> Answer {
    const TEXT: &[u8] = b"the whole text";
    // A save that takes longer than this is no longer one moment, and a busy computer makes one so.
    const MOMENT: Duration = Duration::from_millis(12);
    let start = Instant::now();
    let mut quick = 0;
    while quick < 10 && start.elapsed() < Duration::from_secs(60) {
        let world = World::new()?;
        world.write("scene", TEXT)?;
        let checkpoints = world.open()?;
        let path = world.game().join("scene");
        let (made, took) = std::thread::scope(|scope| {
            let begin = Instant::now();
            let emptied = fs::File::create(&path);
            let saves = scope.spawn(move || -> std::io::Result<Duration> {
                std::thread::sleep(Duration::from_millis(8));
                emptied?.write_all(TEXT)?;
                Ok(begin.elapsed())
            });
            let new = wrensmith_checkpoint::NewCheckpoint {
                now: SystemTime::now(),
                ..asked("one")
            };
            (checkpoints.record(new, &quiet()), saves.join())
        });
        if took.map_err(|_panic| "the program ended")?? > MOMENT {
            continue;
        }
        quick += 1;
        let id = made?.checkpoint.id;
        let file = checkpoints.file(id, "scene".as_ref(), 99, &quiet())?;
        assert_eq!(file.as_deref(), Some(TEXT));
    }
    assert!(quick > 0, "no save was quick enough");
    Ok(())
}

/// Two changes in one moment look the same to the system, so a fresh file is not remembered.
#[test]
fn a_file_that_changed_just_now_is_read_again() -> Answer {
    let world = World::new()?;
    let checkpoints = world.open()?;
    let new = || wrensmith_checkpoint::NewCheckpoint {
        now: SystemTime::now(),
        ..asked("one")
    };
    world.write("a", "a")?;
    let reads = AtomicBool::new(false);
    let progress = |progress: Progress| {
        if progress.step == Step::Reading {
            reads.store(true, Ordering::Relaxed);
        }
    };
    let work = Work::new(&progress, &|| true);
    checkpoints.record(new(), &work)?;
    assert!(reads.swap(false, Ordering::Relaxed));
    checkpoints.record(new(), &work)?;
    assert!(reads.swap(false, Ordering::Relaxed));
    // Later the stamp says enough.
    checkpoints.record(asked("later"), &work)?;
    reads.store(false, Ordering::Relaxed);
    checkpoints.record(asked("later"), &work)?;
    assert!(!reads.load(Ordering::Relaxed));
    Ok(())
}

/// Cargo takes a file for old that is older than the begin of its last build.
#[test]
fn a_build_during_a_restore_does_not_hide_the_file_that_came_back() -> Answer {
    let world = World::new()?;
    world.write("main.rs", "1")?;
    world.write("new.rs", "1")?;
    let made = world.record()?;
    world.write("main.rs", "2")?;
    fs::remove_file(world.game().join("new.rs"))?;
    let game = world.game();
    let built = Mutex::new(None);
    let progress = |progress: Progress| {
        if progress.step == Step::Preparing && progress.done == 2 {
            std::thread::sleep(Duration::from_millis(300));
            if let Ok(mut built) = built.lock() {
                *built = Some((SystemTime::now(), fs::read(game.join("main.rs")).ok()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let work = Work::new(&progress, &|| true);
    world.open()?.restore(made.id, SystemTime::now(), &work)?;
    let (at, read) = built.into_inner()?.ok_or("nothing was built")?;
    assert_eq!(read.as_deref(), Some(&b"2"[..]));
    for name in ["main.rs", "new.rs"] {
        assert!(
            world.game().join(name).metadata()?.modified()? > at,
            "{name}"
        );
    }
    Ok(())
}

/// The restore waits for another session, and a build runs in that time.
#[test]
fn the_time_goes_on_while_a_restore_waits() -> Answer {
    let world = World::new()?;
    world.write("main.rs", "1")?;
    let checkpoints = world.open()?;
    let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
    world.write("main.rs", "2")?;
    let (send, receive) = std::sync::mpsc::channel();
    let send = Mutex::new(send);
    let slow = |progress: Progress| {
        if progress.step == Step::Reading
            && let Ok(send) = send.lock()
        {
            let _sent = send.send(());
            std::thread::sleep(Duration::from_millis(500));
        }
    };
    let built = std::thread::scope(|scope| -> Result<SystemTime, Box<dyn std::error::Error>> {
        let other = scope.spawn(|| {
            let other = world.open().map_err(|error| error.to_string())?;
            let made = other.record(asked("two"), &Work::new(&slow, &|| true));
            made.map(|_| SystemTime::now())
                .map_err(|error| error.to_string())
        });
        receive.recv()?;
        checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
        Ok(other.join().map_err(|_panic| "it ended")??)
    })?;
    let modified = world.game().join("main.rs").metadata()?.modified()?;
    // The other one looks at its clock a moment after it let go of the store.
    assert!(modified + Duration::from_millis(200) > built);
    Ok(())
}
