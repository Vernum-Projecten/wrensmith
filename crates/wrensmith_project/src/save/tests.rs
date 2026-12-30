// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::error::Error;
use std::fs::{self, File, FileTimes};
use std::io;
use std::time::Duration;

use super::flush::flush_with;
use super::swap::set_aside;
use super::{
    Access, ChangeLock, LEFT_BEHIND, Links, PAUSES, SaveError, Saving, copy_aside,
    copy_to_new_file, move_to_free_name, open_real_file, save, save_if, swap, with_patience,
};
use crate::folders::{Build, Folders};

type Outcome = Result<(), Box<dyn Error>>;

/// Answers like a file that a virus scanner holds for `times` tries.
fn held_for(times: usize) -> (io::Result<()>, usize, Duration) {
    let (mut tries, mut waited) = (0, Duration::ZERO);
    let result = with_patience(
        |error| error.kind() == io::ErrorKind::ResourceBusy,
        |pause| waited += pause,
        || {
            tries += 1;
            if tries > times {
                Ok(())
            } else {
                Err(io::ErrorKind::ResourceBusy.into())
            }
        },
    );
    (result, tries, waited)
}

#[test]
fn a_file_that_is_held_for_a_moment_is_tried_again() {
    let (result, tries, waited) = held_for(3);
    assert!(result.is_ok());
    assert_eq!(tries, 4);
    assert_eq!(waited, Duration::from_millis(70));
}

#[test]
fn a_file_that_stays_held_is_an_error_after_two_seconds() {
    let (result, tries, waited) = held_for(usize::MAX);
    assert!(result.is_err());
    assert_eq!(tries, PAUSES.len() + 1);
    assert!(waited < Duration::from_secs(2));
}

#[test]
fn another_error_is_not_tried_again() {
    let mut tries = 0;
    let result = with_patience(
        |_| false,
        |_| panic!("no pause is needed"),
        || {
            tries += 1;
            Err(io::ErrorKind::PermissionDenied.into())
        },
    );
    assert!(result.is_err());
    assert_eq!(tries, 1);
}

#[test]
fn stopping_at_the_last_moment_changes_nothing() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "old")?;
    let saving = save_if(&path, b"new", Access::OnlyUser, || {
        Ok::<_, SaveError>(false)
    })?;
    assert_eq!(saving, Saving::Stopped);
    assert_eq!(fs::read_to_string(&path)?, "old");
    assert_eq!(fs::read_dir(folder.path())?.count(), 1);
    Ok(())
}

#[test]
fn only_old_files_of_an_earlier_crash_are_removed() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    let names = [
        (".a.toml.one.wrensmith-tmp", true, false),
        (".a.toml.two.wrensmith-tmp", false, true),
        (".b.toml.one.wrensmith-tmp", true, true),
        (".a.toml.one.swp", true, true),
    ];
    for (name, old, _) in names {
        let file = File::create(folder.path().join(name))?;
        if old {
            let then = file.metadata()?.modified()? - LEFT_BEHIND * 2;
            file.set_times(FileTimes::new().set_modified(then))?;
        }
    }
    save(&path, b"new", Access::OnlyUser)?;
    for (name, _, stays) in names {
        assert_eq!(folder.path().join(name).exists(), stays, "{name}");
    }
    Ok(())
}

#[test]
fn a_copy_never_overwrites_an_earlier_one() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("settings.toml");
    let first = copy_aside(&path, "broken", b"one")?.path;
    let second = copy_aside(&path, "broken", b"two")?.path;
    let copied = copy_aside(&path, "broken", b"one")?;
    let again = copied.path.clone();
    // Undoing a copy that was there already leaves it.
    copied.undo();
    assert_eq!(first, folder.path().join("settings.broken-1.toml"));
    assert_eq!(second, folder.path().join("settings.broken-2.toml"));
    assert_eq!(again, first);
    assert_eq!(fs::read(first)?, b"one");
    assert_eq!(fs::read(second)?, b"two");
    Ok(())
}

#[cfg(target_os = "macos")]
const REFUSAL: i32 = 45; // `ENOTSUP`

#[cfg(target_os = "linux")]
const REFUSAL: i32 = 95; // `EOPNOTSUPP`

/// A network share on macOS can refuse the strong way to flush. This stands in for one.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn a_place_without_the_strong_flush_gets_the_plain_one() {
    let mut plain = 0;
    let flushed = flush_with(
        || Err(io::Error::from_raw_os_error(REFUSAL)),
        || {
            plain += 1;
            Ok(())
        },
    );
    assert!(flushed.is_ok());
    assert_eq!(plain, 1);
}

#[test]
fn a_flush_that_really_fails_is_an_error() {
    let full = || Err(io::ErrorKind::StorageFull.into());
    let flushed = flush_with(full, || panic!("the disk is full in every way"));
    assert_eq!(
        flushed.map_err(|error| error.kind()),
        Err(io::ErrorKind::StorageFull)
    );
    let flushed = flush_with(
        || Err(io::ErrorKind::Unsupported.into()),
        || Err(io::ErrorKind::StorageFull.into()),
    );
    assert!(flushed.is_err());
    assert!(flush_with(|| Ok(()), || panic!("one flush is enough")).is_ok());
}

#[test]
fn waiting_for_another_change_ends() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let one = ChangeLock::new(&folders, "settings");
    let other = ChangeLock::new(&folders, "settings").with_limit(Duration::from_millis(30));
    let elsewhere = ChangeLock::new(&folders, "windows").with_limit(Duration::ZERO);
    let held = one.hold().map_err(|_held| "held")?;
    assert!(other.hold().is_err());
    assert!(elsewhere.hold().is_ok());
    drop(held);
    assert!(other.hold().is_ok());
    Ok(())
}

#[test]
fn the_time_limit_counts_for_everyone_who_waits_here() -> Outcome {
    let folder = tempfile::tempdir()?;
    let folders = Folders::inside(folder.path(), Build::Release);
    let lock = ChangeLock::new(&folders, "settings").with_limit(Duration::from_millis(30));
    let _held = lock.hold().map_err(|_held| "held already")?;
    let waits = std::thread::scope(|scope| {
        let waits = [(); 3].map(|()| scope.spawn(|| lock.hold().is_err()));
        waits.map(|wait| wait.join().is_ok_and(|gave_up| gave_up))
    });
    assert_eq!(waits, [true; 3]);
    Ok(())
}

/// A disk that cannot exchange two files goes the second way.
#[test]
fn two_files_change_places_and_none_is_lost() -> Outcome {
    for way in [swap, set_aside] {
        let folder = tempfile::tempdir()?;
        let [new, target, aside] = ["new", "target", "aside"].map(|name| folder.path().join(name));
        fs::write(&new, "new")?;
        fs::write(&target, "old")?;
        let old = way(&new, &target, &aside)?;
        assert_eq!(fs::read(&target)?, b"new");
        assert_eq!(fs::read(&old)?, b"old");
        assert_eq!(folder.path().read_dir()?.count(), 2);
        // Without a new file the old one stays where it is.
        fs::remove_file(&old)?;
        assert!(way(&new, &target, &aside).is_err());
        assert_eq!(fs::read(&target)?, b"new");
        // And without an old one nothing moves.
        fs::write(&new, "newer")?;
        fs::remove_file(&target)?;
        let nothing = way(&new, &target, &aside);
        let is_told = nothing.is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        assert!(is_told);
        assert_eq!(fs::read(&new)?, b"newer");
    }
    Ok(())
}

#[test]
fn a_taken_name_is_never_replaced() -> Outcome {
    let folder = tempfile::tempdir()?;
    let [from, to] = ["from", "to"].map(|name| folder.path().join(name));
    fs::write(&from, "from")?;
    fs::write(&to, "to")?;
    let taken = move_to_free_name(&from, &to);
    assert!(taken.is_err_and(|error| error.kind() == io::ErrorKind::AlreadyExists));
    let copied = copy_to_new_file(&from, &to, || true);
    assert!(copied.is_err_and(|error| error.kind() == io::ErrorKind::AlreadyExists));
    assert_eq!(
        (fs::read(&from)?, fs::read(&to)?),
        (b"from".into(), b"to".into())
    );
    fs::remove_file(&to)?;
    move_to_free_name(&from, &to)?;
    assert_eq!(fs::read(&to)?, b"from");
    assert!(copy_to_new_file(&to, &from, || true)?);
    assert_eq!(fs::read(&from)?, b"from");
    Ok(())
}

#[test]
fn only_a_real_file_is_opened() -> Outcome {
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("file");
    fs::write(&file, "text")?;
    assert!(open_real_file(&file, Links::Refuse).is_ok());
    assert!(open_real_file(folder.path(), Links::Refuse).is_err());
    #[cfg(unix)]
    {
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(&file, &link)?;
        assert!(open_real_file(&link, Links::Refuse).is_err());
        assert!(open_real_file(&link, Links::Follow).is_ok());
    }
    Ok(())
}

/// Windows refuses to replace such a file, and waiting does not help.
#[cfg(windows)]
#[test]
fn a_read_only_file_goes_without_a_wait() -> Outcome {
    let folder = tempfile::tempdir()?;
    let [new, target, aside] = ["new", "target", "aside"].map(|name| folder.path().join(name));
    fs::write(&new, "new")?;
    fs::write(&target, "old")?;
    let mut rights = target.metadata()?.permissions();
    rights.set_readonly(true);
    fs::set_permissions(&target, rights)?;
    let start = std::time::Instant::now();
    let old = swap(&new, &target, &aside)?;
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(
        (fs::read(&target)?, fs::read(&old)?),
        (b"new".into(), b"old".into())
    );
    Ok(())
}
