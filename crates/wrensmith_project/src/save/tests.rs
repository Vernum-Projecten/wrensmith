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
use super::{
    Access, ChangeLock, LEFT_BEHIND, PAUSES, SaveError, Saving, copy_aside, look_and_try,
    move_to_free_place, save, save_if, with_patience,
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

/// Saves over a file that is held for two tries. `look` gets the number of the look.
fn save_over_held(
    mut look: impl FnMut(usize) -> Result<bool, &'static str>,
) -> (Result<Result<Saving, io::ErrorKind>, &'static str>, usize) {
    let (mut looks, mut tries) = (0, 0);
    let answer = look_and_try(
        |error| error.kind() == io::ErrorKind::ResourceBusy,
        |_| {},
        &mut || {
            looks += 1;
            look(looks)
        },
        || {
            tries += 1;
            if tries > 2 {
                Ok(())
            } else {
                Err(io::ErrorKind::ResourceBusy.into())
            }
        },
    );
    let answer = answer.map(|saving| saving.map_err(|error| error.kind()));
    (answer, tries)
}

/// On Windows a try can be two seconds after the first look.
#[test]
fn a_file_that_changes_while_it_is_held_is_not_replaced() {
    assert_eq!(save_over_held(|_| Ok(true)), (Ok(Ok(Saving::Saved)), 3));
    let changed = save_over_held(|look| Ok(look < 3));
    assert_eq!(changed, (Ok(Ok(Saving::Stopped)), 2));
    // Who holds the file can also keep us from reading it for a moment.
    let unreadable = save_over_held(|look| if look == 2 { Err("held") } else { Ok(true) });
    assert_eq!(unreadable, (Ok(Ok(Saving::Saved)), 3));
    let broken = save_over_held(|_| Err("broken"));
    assert_eq!(broken, (Err("broken"), 0));
    let gone = save_over_held(|look| if look == 1 { Ok(true) } else { Err("gone") });
    assert_eq!(gone, (Err("gone"), 1));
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

#[test]
fn a_file_moves_to_a_free_place_only() -> io::Result<()> {
    let folder = tempfile::tempdir()?;
    let (from, to) = (folder.path().join("from"), folder.path().join("to"));
    fs::write(&from, "one")?;
    assert!(move_to_free_place(&from, &to)?);
    assert!(!from.exists());
    fs::write(&from, "two")?;
    assert!(!move_to_free_place(&from, &to)?);
    assert_eq!(
        (fs::read(&to)?, fs::read(&from)?),
        (b"one".into(), b"two".into())
    );
    assert!(move_to_free_place(&from, &folder.path().join("none/to")).is_err());
    assert!(from.exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_moves_itself_and_counts_as_something() -> io::Result<()> {
    let folder = tempfile::tempdir()?;
    let (link, to) = (folder.path().join("link"), folder.path().join("to"));
    std::os::unix::fs::symlink("nowhere", &link)?;
    assert!(move_to_free_place(&link, &to)?);
    assert_eq!(fs::read_link(&to)?, std::path::Path::new("nowhere"));
    fs::write(&link, "a file")?;
    assert!(!move_to_free_place(&link, &to)?);
    Ok(())
}

/// The file is in its new place then, and its old name stays too.
#[cfg(unix)]
#[test]
fn a_second_name_that_stays_is_no_failure() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = tempfile::tempdir()?;
    let closed = folder.path().join("closed");
    fs::create_dir_all(&closed)?;
    let (from, to) = (closed.join("from"), folder.path().join("to"));
    fs::write(&from, "one")?;
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o500))?;
    let moved = super::free::without_the_flag(&from, &to);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700))?;
    moved?;
    assert_eq!(fs::read(&to)?, b"one");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_disk_without_that_move_loses_nothing_either() -> io::Result<()> {
    let folder = tempfile::tempdir()?;
    let (from, to) = (folder.path().join("from"), folder.path().join("to"));
    fs::write(&from, "one")?;
    super::free::without_the_flag(&from, &to)?;
    fs::write(&from, "two")?;
    assert!(super::free::without_the_flag(&from, &to).is_err());
    assert_eq!(
        (fs::read(&to)?, fs::read(&from)?),
        (b"one".into(), b"two".into())
    );
    Ok(())
}
