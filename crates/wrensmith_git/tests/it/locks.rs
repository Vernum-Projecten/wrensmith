// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Locks that a Git left behind when it was ended hard.

use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

use wrensmith_git::{HeldBy, NextStep, Problem};

use crate::support::{Answer, App, new_commit, problem, quiet, told, whole};

/// Makes a lock as Git does it, with the number of the one that holds it.
fn lock(file: &Path, holder: Option<u32>) -> std::io::Result<()> {
    fs::write(file, "half")?;
    if let Some(holder) = holder {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        let beside = file.with_file_name(format!("{name}~pid.lock"));
        fs::write(beside, format!("pid {holder}\n"))?;
    }
    Ok(())
}

/// No program has a number as high as this.
const GONE: u32 = 4_000_000_000;

#[test]
fn a_lock_that_was_left_behind_is_removed_after_a_yes() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    assert_eq!(repository.locks()?, []);
    let git = game.folder.join(".git");
    lock(&git.join("index.lock"), Some(GONE))?;
    game.write("new", "x\n")?;
    let new = new_commit("New", whole(&repository.state(&quiet())?, &["new"])?);
    let committed = repository.commit(&new, &quiet())?;
    // The commit itself needs no lock of the index, and only making it known does.
    let left = committed.left.ok_or("the index is locked")?;
    assert!(matches!(left.problem(), Problem::Locked), "{}", told(&left));
    assert_eq!(left.problem().next_step(), NextStep::LookAtLocks);

    let locks = repository.locks()?;
    let [index] = locks.as_slice() else {
        return Err(format!("{locks:?}").into());
    };
    assert_eq!(index.held_by, HeldBy::Nobody);
    repository.remove_lock(index)?;
    assert!(!git.join("index~pid.lock").exists());
    assert_eq!(repository.locks()?, []);
    game.write("new", "y\n")?;
    let new = new_commit("Newer", whole(&repository.state(&quiet())?, &["new"])?);
    let committed = repository.commit(&new, &quiet())?;
    assert!(committed.left.is_none(), "{committed:?}");
    Ok(())
}

#[test]
fn every_lock_of_git_is_found() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    let git = game.folder.join(".git");
    let names = [
        "HEAD.lock",
        "config.lock",
        "index.lock",
        "packed-refs.lock",
        "refs/heads/feature/night.lock",
        "refs/heads/main.lock",
    ];
    fs::create_dir_all(git.join("refs/heads/feature"))?;
    for name in names {
        lock(&git.join(name), Some(GONE))?;
    }
    let locks = repository.locks()?;
    let found: Vec<_> = locks.iter().map(|lock| lock.file.clone()).collect();
    let expected: Vec<_> = names.iter().map(|name| git.join(name)).collect();
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for lock in &locks {
        repository.remove_lock(lock)?;
    }
    assert!(expected.iter().all(|file| !file.exists()));
    repository.state(&quiet())?;
    Ok(())
}

/// Whoever cannot be ruled out keeps the lock.
#[test]
fn a_lock_that_somebody_can_hold_stays() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    let file = game.folder.join(".git/index.lock");
    // Nobody knows who made it, and it is new.
    lock(&file, None)?;
    let locks = repository.locks()?;
    assert_eq!(locks[0].held_by, HeldBy::NotKnown);
    let refused = problem(repository.remove_lock(&locks[0]))?;
    assert!(matches!(refused, Problem::Locked));
    // The number is of an older lock, so it says nothing about this one.
    lock(&file, Some(GONE))?;
    let gone = repository.locks()?.remove(0);
    assert_eq!(gone.held_by, HeldBy::Nobody);
    let beside = File::options()
        .write(true)
        .open(game.folder.join(".git/index~pid.lock"))?;
    beside.set_modified(SystemTime::now() - Duration::from_hours(1))?;
    assert_eq!(repository.locks()?[0].held_by, HeldBy::NotKnown);
    // It became another lock after the question.
    let refused = problem(repository.remove_lock(&gone))?;
    assert!(matches!(refused, Problem::Locked));
    assert_eq!(fs::read_to_string(&file)?, "half");
    Ok(())
}

/// After the question another one comes with the same size and time.
#[test]
fn another_lock_of_the_same_moment_stays() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let repository = game.open()?;
    let file = game.folder.join(".git/index.lock");
    lock(&file, Some(GONE))?;
    let old = repository.locks()?.remove(0);
    fs::write(&file, "HALF")?;
    File::options()
        .write(true)
        .open(&file)?
        .set_modified(old.since)?;
    let refused = problem(repository.remove_lock(&old))?;
    assert!(matches!(refused, Problem::Locked));
    assert_eq!(fs::read_to_string(&file)?, "HALF");
    repository.remove_lock(&repository.locks()?.remove(0))?;
    assert!(!file.exists());
    Ok(())
}

/// A real Git holds the lock, and tells its number when it is new enough for that.
#[cfg(unix)]
#[test]
fn a_git_that_works_is_seen() -> Answer {
    let app = App::new()?;
    let begun = app.path("begun");
    app.settings(&format!(
        "[filter \"slow\"]\n\tsmudge = cat\n\tclean = \"touch '{}'; sleep 3; cat\"",
        begun.display()
    ))?;
    let game = app.game()?;
    game.write(".gitattributes", "*.big filter=slow\n")?;
    game.write("a.big", "x\n")?;
    let repository = game.open()?;
    std::thread::scope(|scope| -> Answer {
        let adding = scope.spawn(|| {
            let words = ["-c", "core.lockfilePid=true", "add", "a.big"];
            game.git(&words).map_err(|error| error.to_string())
        });
        while !begun.exists() && !adding.is_finished() {
            std::thread::yield_now();
        }
        let locks = repository.locks()?;
        assert_eq!(locks.len(), 1, "{locks:?}");
        assert_ne!(locks[0].held_by, HeldBy::Nobody);
        assert!(repository.remove_lock(&locks[0]).is_err());
        let added = adding.join().map_err(|_panic| "adding failed")?;
        added?;
        Ok(())
    })?;
    assert_eq!(repository.locks()?, []);
    Ok(())
}
