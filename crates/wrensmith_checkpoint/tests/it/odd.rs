// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::time::Duration;

use wrensmith_checkpoint::{Why, WhyKept};

use crate::support::{Answer, World, differences, link, quiet};

/// Whoever opens a pipe waits until somebody writes to it.
#[cfg(unix)]
#[test]
fn a_pipe_with_a_known_name_stops_nothing() -> Answer {
    for name in [".gitignore", "CACHEDIR.TAG", "pipe"] {
        let world = World::new()?;
        world.write("folder/a", "a")?;
        make_pipe(&world.game().join("folder").join(name))?;
        let (send, receive) = std::sync::mpsc::channel();
        let around = world.around().to_owned();
        std::thread::spawn(move || {
            let made = World::of(around)
                .record()
                .map_err(|error| error.to_string());
            let _sent = send.send(made.map(|made| (made.files, made.left_out)));
        });
        let made = receive.recv_timeout(Duration::from_secs(20))??;
        assert_eq!(made, (1, 1), "{name}");
    }
    Ok(())
}

#[cfg(unix)]
#[expect(clippy::disallowed_types, reason = "the test needs a real pipe")]
fn make_pipe(at: &Path) -> Answer {
    let made = std::process::Command::new("mkfifo").arg(at).status()?;
    if made.success() {
        Ok(())
    } else {
        Err("no pipe".into())
    }
}

/// The Finder calls this "Locked".
#[cfg(target_os = "macos")]
#[expect(
    clippy::disallowed_types,
    reason = "the test needs a file that is locked"
)]
pub(crate) fn lock(path: &Path, is_locked: bool) -> std::io::Result<()> {
    let flag = if is_locked { "uchg" } else { "nouchg" };
    std::process::Command::new("/usr/bin/chflags")
        .args([flag.as_ref(), path.as_os_str()])
        .status()
        .map(|_| ())
}

#[cfg(target_os = "macos")]
#[test]
fn a_locked_file_is_recorded_and_stays() -> Answer {
    use wrensmith_checkpoint::Rule;

    use crate::support::asked;
    for size in [10, 400_000] {
        let world = World::new()?;
        for name in ["a", "locked", "z"] {
            world.write(name, vec![1; size])?;
        }
        let made = world.record()?;
        for name in ["a", "locked", "locked and new", "z"] {
            world.write(name, vec![2; size])?;
        }
        let locked = ["locked", "locked and new"].map(|name| world.game().join(name));
        for path in &locked {
            lock(path, true)?;
        }
        let checkpoints = world.open()?;
        let second = checkpoints.record(asked("two"), &quiet())?.checkpoint;
        assert_eq!((second.files, second.left_out), (4, 0), "{size}");
        checkpoints.clean_up(Rule::default(), crate::support::later(), &quiet())?;
        let restored = checkpoints.restore(made.id, crate::support::later(), &quiet())?;
        let kept: Vec<_> = restored
            .kept
            .iter()
            .map(|(path, why)| (path.to_string(), *why))
            .collect();
        let expected = ["locked", "locked and new"].map(|name| (name.to_owned(), WhyKept::Locked));
        assert_eq!(kept, expected, "{size}");
        for (name, state) in [("a", 1), ("locked", 2), ("locked and new", 2), ("z", 1)] {
            assert_eq!(
                fs::read(world.game().join(name))?,
                vec![state; size],
                "{name}"
            );
        }
        assert_eq!(checkpoints.unfinished(&quiet())?, None);
        for path in &locked {
            lock(path, false)?;
        }
    }
    Ok(())
}

/// The user's own list is often a link into a folder with settings. Git follows it.
#[test]
fn a_list_of_the_user_that_is_a_link_counts() -> Answer {
    let world = World::new()?;
    world.write("passwords.txt", "secret")?;
    world.write("folder/other.txt", "text")?;
    fs::write(world.path("rules"), "passwords.txt\n")?;
    link("rules".as_ref(), &world.path(".gitignore"))?;
    let list = world.path(".gitignore");
    let list = list.to_string_lossy().replace('\\', "/");
    let settings = format!("[core]\nexcludesFile = {list}\n");
    fs::write(world.path("git settings"), settings)?;
    // One in the project does not count when it is a link. Git reads none there.
    fs::write(world.path("other rules"), "other.txt\n")?;
    link(
        "../../other rules".as_ref(),
        &world.game().join("folder/.gitignore"),
    )?;
    world.write("folder/passwords.txt/inside", "")?;
    let left_out = world.open()?.would_leave_out(&quiet())?;
    let found: Vec<_> = left_out
        .iter()
        .map(|one| (one.path.to_string().replace('\\', "/"), one.why))
        .collect();
    let expected = ["folder/passwords.txt", "passwords.txt"];
    let expected = expected.map(|path| (path.to_owned(), Why::Ignored));
    assert_eq!(found, expected);
    Ok(())
}

/// A folder is no cache because a link in it leads to the mark of another one.
#[test]
fn a_link_to_the_mark_of_a_cache_is_no_mark() -> Answer {
    let world = World::new()?;
    let mark = "Signature: 8a477f597d28d172789f06886806bc55\n";
    fs::write(world.path("mark"), mark)?;
    world.write("folder/a", "a")?;
    link(
        &world.path("mark"),
        &world.game().join("folder/CACHEDIR.TAG"),
    )?;
    assert_eq!(world.open()?.would_leave_out(&quiet())?, []);
    Ok(())
}

/// A checkpoint has something under a name that only secrets have now.
#[test]
fn a_secret_stays_out_when_a_folder_had_its_name() -> Answer {
    let world = World::new()?;
    world.write(".env/x", "1")?;
    let made = world.record()?;
    fs::remove_dir_all(world.game().join(".env"))?;
    world.write(".env", "KEY=a secret")?;
    let restored = world.restore(made.id)?;
    assert_eq!(fs::read(world.game().join(".env"))?, b"KEY=a secret");
    assert_eq!(crate::repair::damage(&world, b"KEY=a secret")?, 0);
    let kept: Vec<_> = restored.kept.iter().map(|(_, why)| *why).collect();
    assert_eq!(kept, [WhyKept::InTheWay]);
    assert_eq!(restored.removed.len(), 0);
    Ok(())
}

/// The folder around it is left out as a whole, so nothing in there has a reason of its own.
#[test]
fn what_is_never_recorded_is_found_in_a_folder_that_is_left_out() -> Answer {
    let mark = "Signature: 8a477f597d28d172789f06886806bc55\n";
    for (name, text) in [(".gitignore", "deep/\n"), ("deep/CACHEDIR.TAG", mark)] {
        let world = World::new()?;
        for file in ["deep/keys/.env/x", "deep/lib/changed", "deep/lib/gone"] {
            world.write(file, "1")?;
        }
        let made = world.record()?;
        world.write(name, text)?;
        fs::remove_dir_all(world.game().join("deep/keys/.env"))?;
        world.write("deep/keys/.env", "KEY=a secret")?;
        world.write("deep/lib/.git/HEAD", "ref: refs/heads/main\n")?;
        world.write("deep/lib/changed", "2")?;
        fs::remove_file(world.game().join("deep/lib/gone"))?;
        let restored = world.restore(made.id)?;
        let secret = fs::read(world.game().join("deep/keys/.env"))?;
        assert_eq!(secret, b"KEY=a secret", "{name}");
        assert_eq!(crate::repair::damage(&world, &secret)?, 0, "{name}");
        assert_eq!(fs::read(world.game().join("deep/lib/changed"))?, b"2");
        assert!(!world.game().join("deep/lib/gone").exists());
        let mut whys: Vec<_> = restored.kept.iter().map(|(_, why)| *why).collect();
        whys.retain(|why| *why != WhyKept::NotInCheckpoint);
        let other = WhyKept::AnotherRepository;
        assert_eq!(whys, [WhyKept::InTheWay, other, other], "{name}");
        let left_out = world.open()?.left_out(restored.before, &quiet())?;
        assert!(left_out.iter().any(|one| one.why == Why::Secret));
    }
    Ok(())
}

/// Two names of one file. Taking one away changes what the system says about the other.
#[test]
fn both_names_of_one_file_come_back() -> Answer {
    let world = World::new()?;
    world.write("a", "1")?;
    fs::hard_link(world.game().join("a"), world.game().join("b"))?;
    let made = world.record()?;
    world.write("a", "2")?;
    let restored = world.restore(made.id)?;
    assert_eq!(restored.kept, []);
    for name in ["a", "b"] {
        assert_eq!(fs::read(world.game().join(name))?, b"1", "{name}");
    }
    Ok(())
}

/// The walk needs no more of the stack for a deep folder.
#[cfg(unix)]
#[test]
fn a_very_deep_folder_does_not_end_the_app() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    let deep = "d/".repeat(450);
    fs::create_dir_all(world.game().join(&deep))?;
    let around = world.around().to_owned();
    let small = std::thread::Builder::new().stack_size(128 * 1024);
    let made = small.spawn(move || {
        World::of(around)
            .record()
            .map(|made| made.files)
            .map_err(|error| error.to_string())
    })?;
    let files = made.join().map_err(|_panic| "it ended")??;
    assert_eq!(files, 1);
    Ok(())
}

/// The disk of macOS and Windows takes both names for one folder.
#[test]
fn another_repository_is_found_under_other_letters_too() -> Answer {
    let world = World::new()?;
    world.write("Engine/x", "1")?;
    world.write("Engine/y", "1")?;
    let made = world.record()?;
    fs::rename(world.game().join("Engine"), world.game().join("engine"))?;
    world.write("engine/.git/HEAD", "ref: refs/heads/main\n")?;
    world.write("engine/x", "2")?;
    fs::remove_file(world.game().join("engine/y"))?;
    let restored = world.restore(made.id)?;
    assert_eq!(fs::read(world.game().join("engine/x"))?, b"2");
    if cfg!(any(windows, target_os = "macos")) {
        assert!(!world.game().join("engine/y").exists());
        let whys: Vec<_> = restored.kept.iter().map(|(_, why)| *why).collect();
        assert_eq!(whys, [WhyKept::AnotherRepository; 2]);
    }
    Ok(())
}

/// Only the name of the folder changed, so each file is there under both names for such a disk.
#[test]
fn a_folder_with_other_letters_keeps_its_files() -> Answer {
    let world = World::new()?;
    world.write("Assets/tree", "tree")?;
    let then = world.there()?;
    let made = world.record()?;
    fs::rename(world.game().join("Assets"), world.game().join("assets"))?;
    let restored = world.restore(made.id)?;
    assert_eq!(restored.kept, []);
    assert_eq!(differences(&then, &world.there()?), Vec::<String>::new());
    Ok(())
}
