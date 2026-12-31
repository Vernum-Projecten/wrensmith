// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use wrensmith_checkpoint::{Progress, RestoreError, Rule, Step, StoreError, Way, WhyKept, Work};

use crate::support::{Answer, World, asked, later, quiet};

/// Lists the files below a folder.
fn files(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let (mut found, mut waiting) = (Vec::new(), vec![folder.to_owned()]);
    while let Some(folder) = waiting.pop() {
        for entry in folder.read_dir()? {
            let path = entry?.path();
            if path.is_dir() {
                waiting.push(path);
            } else {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// Changes a content wherever the store has it, as a disk that gets old does. The size stays.
pub(crate) fn damage(world: &World, content: &[u8]) -> Result<usize, Box<dyn std::error::Error>> {
    let mut damaged = 0;
    for path in files(&world.store()?)? {
        let mut bytes = fs::read(&path)?;
        let start = content.get(..content.len().min(64)).unwrap_or(content);
        let place = bytes.windows(start.len()).position(|part| part == start);
        if let Some(byte) = place.and_then(|place| bytes.get_mut(place)) {
            *byte ^= 0xff;
            fs::write(&path, bytes)?;
            damaged += 1;
        }
    }
    Ok(damaged)
}

/// The store says that it has a content, and the only good copy is the one in the project.
#[test]
fn a_restore_does_not_trust_a_damaged_store() -> Answer {
    for size in [100, 400_000] {
        // The time says whether the file is read again or only its stamp is compared.
        for now in [SystemTime::now(), crate::support::later()] {
            let world = World::new()?;
            let (first, second) = (vec![b'X'; size], vec![b'Y'; size]);
            world.write("model", &first)?;
            let checkpoints = world.open()?;
            checkpoints.record(asked("one"), &quiet())?;
            world.write("model", &second)?;
            let other = checkpoints.record(asked("two"), &quiet())?.checkpoint;
            world.write("model", &first)?;
            checkpoints.record(asked("three"), &quiet())?;
            assert_eq!(damage(&world, &first)?, 1);
            let restored = checkpoints.restore(other.id, now, &quiet())?;
            assert_eq!(fs::read(world.game().join("model"))?, second);
            checkpoints.restore(restored.before, now, &quiet())?;
            assert_eq!(fs::read(world.game().join("model"))?, first, "{size}");
        }
    }
    Ok(())
}

/// The store remembers the content of a file whose time and size stay the same. On Windows and FAT a
/// program can change the file all the same, so here the memory is wrong on every system.
#[test]
fn a_wrong_memory_loses_no_content() -> Answer {
    use std::fmt::Write as _;

    use sha2::{Digest as _, Sha256};
    let hash = |content: &str| {
        let mut text = String::new();
        for byte in Sha256::digest(content) {
            let _written = write!(text, "{byte:02x}");
        }
        text
    };
    let world = World::new()?;
    world.write("replaced", "one")?;
    let checkpoints = world.open()?;
    let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
    for name in ["replaced", "removed"] {
        world.write(name, "new")?;
    }
    world.write("other", "old")?;
    checkpoints.record(asked("two"), &quiet())?;
    let seen = world.store()?.join("seen");
    let bytes = fs::read(&seen)?;
    let (new, old) = (hash("new"), hash("old"));
    let mut wrong = bytes.clone();
    let mut count = 0;
    for place in 0..=bytes.len().saturating_sub(new.len()) {
        if bytes[place..].starts_with(new.as_bytes()) {
            wrong[place..place + new.len()].copy_from_slice(old.as_bytes());
            count += 1;
        }
    }
    assert_eq!(count, 2);
    fs::write(&seen, wrong)?;
    let restored = checkpoints.restore(made.id, crate::support::later(), &quiet())?;
    assert_eq!(restored.kept, []);
    assert_eq!(fs::read(world.game().join("replaced"))?, b"one");
    for name in ["replaced", "removed"] {
        let file = checkpoints.file(restored.before, name.as_ref(), 9, &quiet())?;
        assert_eq!(file.as_deref(), Some(&b"new"[..]), "{name}");
    }
    Ok(())
}

/// The list of a folder is a content too, and stands in the store already.
#[test]
fn a_damaged_list_is_written_again() -> Answer {
    let world = World::new()?;
    world.write("folder/a file with a name", "1")?;
    world.record()?;
    assert_eq!(damage(&world, b"[{\"name\":\"a file with a name\"")?, 1);
    let made = world.record()?;
    fs::remove_dir_all(world.game().join("folder"))?;
    world.restore(made.id)?;
    let read = fs::read(world.game().join("folder/a file with a name"))?;
    assert_eq!(read, b"1");
    Ok(())
}

#[test]
fn a_small_content_that_is_damaged_comes_not_back() -> Answer {
    let world = World::new()?;
    let old = b"an old state of this scene";
    world.write("scene", old)?;
    let made = world.record()?;
    assert_eq!(damage(&world, old)?, 1);
    world.write("scene", "new")?;
    let shown = world.open()?.file(made.id, "scene".as_ref(), 99, &quiet());
    assert!(matches!(shown, Err(StoreError::Damaged(_))), "{shown:?}");
    let restored = world.open()?.restore(made.id, SystemTime::now(), &quiet());
    let is_damaged = matches!(&restored, Err(RestoreError::Damaged(files)) if files.len() == 1);
    assert!(is_damaged, "{restored:?}");
    assert_eq!(fs::read(world.game().join("scene"))?, b"new");
    Ok(())
}

/// A whole file of the store is gone, empty, too short or no text any more.
#[test]
fn a_checkpoint_repairs_what_is_missing_in_the_store() -> Answer {
    let large = vec![7; 400_000];
    let ways: [fn(&Path) -> std::io::Result<()>; 3] = [
        |path| fs::remove_file(path),
        |path| fs::write(path, ""),
        |path| fs::write(path, "{"),
    ];
    for way in ways {
        for end in ["pack", "json", "large"] {
            let world = World::new()?;
            world.write("small", "small")?;
            world.write("large", &large)?;
            world.record()?;
            let store = world.store()?;
            let all = files(&store.join(if end == "large" { "files" } else { "packs" }))?;
            let is_meant = |path: &&PathBuf| {
                end == "large" || path.extension().is_some_and(|found| found == end)
            };
            let one = all.iter().find(is_meant).ok_or("no file")?;
            way(one)?;
            let checkpoints = world.open()?;
            let made = checkpoints.record(asked("again"), &quiet())?.checkpoint;
            let file = |name: &str| checkpoints.file(made.id, name.as_ref(), 1_000_000, &quiet());
            assert_eq!(file("small")?.as_deref(), Some(&b"small"[..]), "{end}");
            assert_eq!(file("large")?, Some(large.clone()), "{end}");
        }
    }
    Ok(())
}

/// What the first checkpoint alone had is lost, and somebody has to hear it.
#[test]
fn a_missing_part_of_the_store_is_told_with_the_next_checkpoint() -> Answer {
    let ways: [fn(&Path) -> std::io::Result<()>; 2] = [
        |path| fs::remove_file(path),
        |path| {
            let half = path.metadata()?.len().div_ceil(2);
            fs::File::options().write(true).open(path)?.set_len(half)
        },
    ];
    for way in ways {
        for folder in ["packs", "files"] {
            let world = World::new()?;
            let size = if folder == "files" { 400_000 } else { 1_000 };
            world.write("stays", vec![1; size])?;
            world.write("changes", vec![2; size])?;
            let checkpoints = world.open()?;
            let first = checkpoints.record(asked("one"), &quiet())?;
            assert_eq!(first.damaged, []);
            for path in files(&world.store()?.join(folder))? {
                if path.extension().is_none_or(|end| end != "json") {
                    way(&path)?;
                }
            }
            // As long as the project has everything, nothing is lost.
            let again = checkpoints.record(asked("two"), &quiet())?;
            assert_eq!(again.damaged, [], "{folder}");
            for path in files(&world.store()?.join(folder))? {
                if path.extension().is_none_or(|end| end != "json") {
                    way(&path)?;
                }
            }
            world.write("changes", vec![3; size])?;
            let made = checkpoints.record(asked("three"), &quiet())?;
            let earlier = [first.checkpoint.id, again.checkpoint.id];
            assert_eq!(made.damaged, earlier, "{folder}");
            for (name, byte) in [("stays", 1), ("changes", 3)] {
                let id = made.checkpoint.id;
                let file = checkpoints.file(id, name.as_ref(), 1_000_000, &quiet())?;
                assert_eq!(file, Some(vec![byte; size]), "{folder} {name}");
            }
        }
    }
    Ok(())
}

/// The size is right, so only reading it tells.
#[test]
fn a_look_through_the_store_finds_a_changed_content() -> Answer {
    for size in [100, 400_000] {
        let world = World::new()?;
        let content = |byte: u8| vec![byte; size];
        world.write("model", content(b'X'))?;
        world.write("other", "other")?;
        let checkpoints = world.open()?;
        let first = checkpoints.record(asked("one"), &quiet())?.checkpoint;
        assert_eq!(checkpoints.check(&quiet())?, []);
        assert_eq!(damage(&world, &content(b'X'))?, 1);
        assert_eq!(checkpoints.check(&quiet())?, [first.id], "{size}");
        // The file did not change, and is recorded again all the same.
        let second = checkpoints.record(asked("two"), &quiet())?;
        assert_eq!(second.damaged, [], "{size}");
        assert_eq!(checkpoints.check(&quiet())?, []);
        let file = checkpoints.file(first.id, "model".as_ref(), 1_000_000, &quiet())?;
        assert_eq!(file, Some(content(b'X')), "{size}");
        // Without it in the project it stays lost, and that is told until the checkpoints go.
        world.write("model", content(b'Y'))?;
        assert!(damage(&world, &content(b'X'))? >= 1);
        let both = [first.id, second.checkpoint.id];
        assert_eq!(checkpoints.check(&quiet())?, both, "{size}");
        let third = checkpoints.record(asked("three"), &quiet())?;
        assert_eq!(third.damaged, both, "{size}");
        for id in both {
            checkpoints.delete(id, &quiet())?;
        }
        assert_eq!(checkpoints.check(&quiet())?, []);
        assert_eq!(checkpoints.record(asked("four"), &quiet())?.damaged, []);
    }
    Ok(())
}

/// Stopping it, or another session at the same time, does no harm.
#[test]
fn a_look_through_the_store_can_be_stopped() -> Answer {
    let world = World::new()?;
    for number in 0..50 {
        world.write(&format!("{number}"), format!("{number}"))?;
    }
    let checkpoints = world.open()?;
    checkpoints.record(asked("one"), &quiet())?;
    let is_checking = std::sync::atomic::AtomicBool::new(false);
    let progress = |progress: Progress| {
        if progress.step == Step::Checking {
            is_checking.store(true, Ordering::Relaxed);
        }
    };
    let goes_on = || !is_checking.load(Ordering::Relaxed);
    let stopped = checkpoints.check(&Work::new(&progress, &goes_on));
    assert!(matches!(stopped, Err(StoreError::Stopped)), "{stopped:?}");
    assert_eq!(checkpoints.check(&quiet())?, []);
    Ok(())
}

/// Everything else comes back, and the damaged ones stay as they are.
#[test]
fn a_restore_goes_on_without_what_is_damaged() -> Answer {
    let world = World::new()?;
    let files = ["good", "wrong", "folder/wrong too", "lost/a", "lost/b"];
    for name in files {
        world.write(name, format!("first {name}"))?;
    }
    let first = world.record()?;
    for name in files {
        world.write(name, format!("second {name}"))?;
    }
    world.write("lost/new", "second")?;
    let present = world.there()?;
    world.record()?;
    for content in ["first wrong", "first folder/wrong too", "[{\"name\":\"a\""] {
        // Both lists of the last folder begin the same.
        assert!(damage(&world, content.as_bytes())? >= 1, "{content}");
    }
    let checkpoints = world.open()?;
    let restored = checkpoints.restore(first.id, SystemTime::now(), &quiet());
    let Err(RestoreError::Damaged(damaged)) = restored else {
        return Err(format!("{restored:?}").into());
    };
    let damaged: Vec<_> = damaged.iter().map(|path| path.raw().clone()).collect();
    let folder = |name: &str| Path::new("folder").join(name);
    let expected = [folder("wrong too"), "lost".into(), "wrong".into()];
    assert_eq!(damaged, expected);
    assert_eq!(world.there()?, present);
    assert_eq!(checkpoints.unfinished(&quiet())?, None);
    let now = SystemTime::now();
    let restored = checkpoints.restore_without_damaged(first.id, now, &quiet())?;
    let kept = restored.kept.iter();
    let kept = kept.filter(|(_, why)| *why == WhyKept::Damaged);
    let kept: Vec<_> = kept.map(|(path, _)| path.raw().clone()).collect();
    assert_eq!(kept, expected);
    assert_eq!(fs::read(world.game().join("good"))?, b"first good");
    let stays = ["wrong", "folder/wrong too", "lost/a", "lost/b"];
    for name in stays {
        let text = fs::read_to_string(world.game().join(name))?;
        assert_eq!(text, format!("second {name}"));
    }
    assert_eq!(fs::read(world.game().join("lost/new"))?, b"second");
    // That can be undone, as always.
    checkpoints.restore(restored.before, SystemTime::now(), &quiet())?;
    assert_eq!(world.there()?, present);
    Ok(())
}

/// A folder stands where the damaged file was. Its files stay too.
#[test]
fn a_damaged_file_takes_nothing_away() -> Answer {
    let world = World::new()?;
    world.write("tree", "a tree of the first state")?;
    let first = world.record()?;
    fs::remove_file(world.game().join("tree"))?;
    world.write("tree/leaf", "a leaf")?;
    assert_eq!(damage(&world, b"a tree of the first state")?, 1);
    let checkpoints = world.open()?;
    let now = SystemTime::now();
    checkpoints.restore_without_damaged(first.id, now, &quiet())?;
    assert_eq!(fs::read(world.game().join("tree/leaf"))?, b"a leaf");
    Ok(())
}

/// Nobody has to stay in a mixed state because the store lost a file.
#[test]
fn a_stopped_restore_goes_on_without_what_is_damaged() -> Answer {
    for way in [Way::On, Way::Back] {
        let world = World::new()?;
        for text in ["first", "second"] {
            for name in ["a", "b", "z"] {
                world.write(name, format!("{text} state of {name}"))?;
            }
            if text == "first" {
                world.record()?;
            }
        }
        assert!(!crate::stopped::restore_and_end(
            world.around(),
            "changing 1"
        )?);
        // One that is not there any more, so that nothing can repair the store.
        let (name, lost) = match way {
            Way::On => ("z", "first state of z"),
            Way::Back => ("a", "second state of a"),
        };
        assert!(damage(&world, lost.as_bytes())? >= 1);
        for path in files(&world.game())? {
            if fs::read(&path)?.starts_with(lost.as_bytes()) {
                fs::write(path, "written since")?;
            }
        }
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(way, SystemTime::now(), &quiet());
        let is_damaged = matches!(&finished, Err(RestoreError::Damaged(files)) if files.len() == 1);
        assert!(is_damaged, "{way:?}: {finished:?}");
        assert!(checkpoints.unfinished(&quiet())?.is_some());
        let now = SystemTime::now();
        let finished = checkpoints.finish_without_damaged(way, now, &quiet())?;
        let kept = finished.ok_or("nothing to finish")?.kept;
        assert!(
            kept.iter()
                .any(|(path, why)| { path.to_string() == name && *why == WhyKept::Damaged })
        );
        assert_eq!(checkpoints.unfinished(&quiet())?, None);
    }
    Ok(())
}

/// The first try can give back a text and then stop at a damaged file. The next one tells of both.
#[test]
fn what_an_earlier_try_gave_back_is_told_in_the_end() -> Answer {
    use std::io::Write as _;
    for way in [Way::On, Way::Back] {
        let world = World::new()?;
        for text in ["first", "second"] {
            for name in ["a", "y", "z"] {
                world.write(name, format!("{text} state of {name}"))?;
            }
            if text == "first" {
                world.record()?;
            }
        }
        let path = world.game().join("a");
        let mut held = fs::File::options().write(true).open(path)?;
        assert!(!crate::stopped::restore_and_end(
            world.around(),
            "changing 1"
        )?);
        held.write_all(b"held text")?;
        world.write("a", "written since")?;
        // Nothing can repair the store, because the project has neither of these.
        let lost = match way {
            Way::On => "first state of z",
            Way::Back => "second state of a",
        };
        world.write("z", "written since too")?;
        assert!(damage(&world, lost.as_bytes())? >= 1, "{way:?}");
        for path in files(&world.game())? {
            if fs::read(&path)?.starts_with(lost.as_bytes()) {
                fs::write(path, "written since")?;
            }
        }
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(way, SystemTime::now(), &quiet());
        let is_damaged = matches!(&finished, Err(RestoreError::Damaged(files)) if files.len() == 1);
        assert!(is_damaged, "{way:?}: {finished:?}");
        // A rule can take every checkpoint that nobody needs, and somebody will ask for this text.
        checkpoints.clean_up(Rule { days: 0, newest: 0 }, later(), &quiet())?;
        let now = SystemTime::now();
        let finished = checkpoints.finish_without_damaged(way, now, &quiet())?;
        let finished = finished.ok_or("nothing to finish")?;
        let mut given = finished.given_back.iter();
        let given = given.find(|given| given.file.to_string() == "a");
        let given = given.ok_or_else(|| format!("{way:?}: {finished:?}"))?;
        let id = given.checkpoint.ok_or("no checkpoint has it")?;
        let text = checkpoints.file(id, given.now.raw(), 99, &quiet())?;
        let text = text.ok_or("it is not there")?;
        assert!(text.starts_with(b"held text"), "{way:?}: {text:?}");
    }
    Ok(())
}

/// What a look found before it was stopped is known with the next checkpoint.
#[test]
fn a_look_that_was_stopped_forgets_nothing() -> Answer {
    // So many contents are left when it stops. The large one takes the longest, so it is the last one.
    for left in [0, 1] {
        let world = World::new()?;
        for number in 0..50 {
            world.write(&format!("{number}"), format!("number {number}."))?;
        }
        world.write("large", vec![7; 20_000_000])?;
        let first = world.record()?;
        for number in 0..50 {
            world.write(&format!("{number}"), "another one")?;
        }
        assert_eq!(damage(&world, b"number 7.")?, 1);
        let checkpoints = world.open()?;
        let is_over = std::sync::atomic::AtomicBool::new(false);
        let progress = |progress: Progress| {
            if progress.step == Step::Checking && Some(progress.done + left) == progress.total {
                is_over.store(true, Ordering::Relaxed);
            }
        };
        let goes_on = || !is_over.load(Ordering::Relaxed);
        let stopped = checkpoints.check(&Work::new(&progress, &goes_on));
        assert!(matches!(stopped, Err(StoreError::Stopped)), "{stopped:?}");
        let recorded = checkpoints.record(asked("two"), &quiet())?;
        assert_eq!(recorded.damaged, [first.id], "{left}");
    }
    Ok(())
}

/// Without its first list a checkpoint is only a heap of texts, and the answer says so.
/// The list that names a damaged content is damaged as well, so nobody can say what needs it.
#[test]
fn damage_below_a_damaged_list_is_not_forgotten() -> Answer {
    let world = World::new()?;
    world.write("folder/x", "text of x")?;
    world.write("y", "y")?;
    let one = world.record()?.id;
    let checkpoints = world.open()?;
    assert_eq!(damage(&world, b"text of x")?, 1);
    assert_eq!(checkpoints.check(&quiet())?, [one]);
    assert_eq!(damage(&world, b"[{\"name\":\"x\"")?, 1);
    assert_eq!(checkpoints.check(&quiet())?, [one]);
    // The project still has both, so the next checkpoint writes both again.
    let recorded = checkpoints.record(asked("two"), &quiet())?;
    assert_eq!(recorded.damaged, []);
    assert_eq!(checkpoints.check(&quiet())?, [], "it is really whole");
    Ok(())
}

#[test]
fn a_checkpoint_without_its_first_list_says_so() -> Answer {
    let world = World::new()?;
    world.write("only first", "one")?;
    let first = world.record()?;
    fs::remove_file(world.game().join("only first"))?;
    world.write("only second", "two")?;
    let second = world.record()?;
    assert_eq!(damage(&world, b"[{\"name\":\"only first\"")?, 1);
    let present = world.there()?;
    let checkpoints = world.open()?;
    let now = SystemTime::now();
    for answer in [
        checkpoints.restore(first.id, now, &quiet()),
        checkpoints.restore_without_damaged(first.id, now, &quiet()),
    ] {
        let Err(RestoreError::Before(StoreError::NoList(id))) = answer else {
            return Err(format!("{answer:?}").into());
        };
        assert_eq!(id, first.id);
        assert_eq!(world.there()?, present);
    }
    // The others work as before.
    checkpoints.restore(second.id, now, &quiet())?;
    assert_eq!(world.there()?, present);
    Ok(())
}

/// Nobody has to stay in a mixed state, also when nothing is known about both ways.
#[test]
fn a_stopped_restore_ends_without_any_list() -> Answer {
    let world = World::new()?;
    for text in ["first", "second"] {
        for path in files(&world.game())? {
            fs::remove_file(path)?;
        }
        world.write(&format!("{text} a"), text)?;
        world.write(&format!("{text} b"), text)?;
        if text == "first" {
            world.record()?;
        }
    }
    assert!(!crate::stopped::restore_and_end(
        world.around(),
        "changing 1"
    )?);
    for text in ["first", "second"] {
        let list = format!("[{{\"name\":\"{text} a\"");
        assert!(damage(&world, list.as_bytes())? >= 1, "{text}");
    }
    world.write("since", "since")?;
    let checkpoints = world.open()?;
    let now = SystemTime::now();
    for way in [Way::On, Way::Back] {
        let finished = checkpoints.finish(way, now, &quiet());
        let has_no_list = matches!(finished, Err(RestoreError::Before(StoreError::NoList(_))));
        assert!(has_no_list, "{way:?}: {finished:?}");
    }
    let before = there_without_ours(&world)?;
    let finished = checkpoints.finish_without_damaged(Way::Back, now, &quiet())?;
    let finished = finished.ok_or("nothing to finish")?;
    assert_eq!(
        (finished.written, finished.removed),
        (Vec::new(), Vec::new())
    );
    let after = world.there()?;
    assert!(
        before
            .iter()
            .all(|(name, what)| after.get(name) == Some(what))
    );
    assert_eq!(checkpoints.unfinished(&quiet())?, None);
    checkpoints.record(asked("three"), &quiet())?;
    Ok(())
}

fn there_without_ours(
    world: &World,
) -> Result<std::collections::BTreeMap<String, crate::support::There>, Box<dyn std::error::Error>> {
    let mut there = world.there()?;
    there.retain(|name, _| !name.contains(".wrensmith-restoring-"));
    Ok(there)
}

#[cfg(unix)]
const FOLDER: &str = "WRENSMITH_TEST_FULL";

/// Records in a program that may write only small files. Another test starts it.
#[cfg(unix)]
#[test]
fn a_program_that_cannot_write_large_files() -> Answer {
    let Ok(folder) = std::env::var(FOLDER) else {
        return Ok(());
    };
    let world = World::of(folder.into());
    let checkpoints = world.open()?;
    let made = checkpoints.record(asked("one"), &quiet());
    println!("answer: {made:?}");
    Ok(())
}

/// A copy that fails halfway takes no room afterwards, or a full disk would stay full.
#[cfg(unix)]
#[expect(clippy::disallowed_types, reason = "only a shell sets the limit")]
#[test]
fn a_copy_that_does_not_become_whole_leaves_nothing() -> Answer {
    let world = World::new()?;
    let large = world.game().join("large");
    world.write("large", vec![1; 3_000_000])?;
    // A disk that shares the room copies in one step. It cannot do so for a locked file.
    #[cfg(target_os = "macos")]
    crate::odd::lock(&large, true)?;
    let output = std::process::Command::new("/bin/sh")
        .args(["-c", "ulimit -f 2000; trap '' XFSZ; exec \"$0\" \"$@\""])
        .arg(std::env::current_exe()?)
        .args([
            "--exact",
            "repair::a_program_that_cannot_write_large_files",
            "--nocapture",
        ])
        .env(FOLDER, world.around())
        .output()?;
    #[cfg(target_os = "macos")]
    crate::odd::lock(&large, false)?;
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("answer: "), "{output:?}");
    let store = world.store()?;
    let size: u64 = files(&store)?
        .iter()
        .filter_map(|path| Some(path.metadata().ok()?.len()))
        .sum();
    // Where the system shares the room, the limit does not count.
    let is_shared = text.contains("left_out: 0");
    assert!(is_shared || size < 100_000, "{size}: {text}");
    assert!(large.exists());
    Ok(())
}

/// A session that ended in the middle leaves files that nobody names.
#[test]
fn what_an_unfinished_checkpoint_left_goes() -> Answer {
    let world = World::new()?;
    world.record()?;
    let left = world.store()?.join("unfinished/content-abc");
    fs::write(&left, vec![0; 100_000])?;
    world.record()?;
    assert!(!left.exists());
    Ok(())
}
