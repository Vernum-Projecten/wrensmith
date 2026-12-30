// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_checkpoint::{RestoreError, StoreError};

use crate::support::{Answer, World, asked, quiet};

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
            let other = checkpoints.record(asked("two"), &quiet())?;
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
    let made = checkpoints.record(asked("one"), &quiet())?;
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
    let is_damaged = matches!(restored, Err(RestoreError::Before(StoreError::Damaged(_))));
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
            let made = checkpoints.record(asked("again"), &quiet())?;
            let file = |name: &str| checkpoints.file(made.id, name.as_ref(), 1_000_000, &quiet());
            assert_eq!(file("small")?.as_deref(), Some(&b"small"[..]), "{end}");
            assert_eq!(file("large")?, Some(large.clone()), "{end}");
        }
    }
    Ok(())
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
