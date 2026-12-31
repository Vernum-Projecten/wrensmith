// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::error::Error;
use std::fs::{self, File, FileTimes};
use std::io;
use std::path::Path;
use std::time::Duration;

use super::flush::flush_with;
use super::swap::{Swapped, set_aside};
use super::{
    Access, ChangeLock, LEFT_BEHIND, Links, PAUSES, SaveError, Saving, copy_aside,
    copy_to_new_file, look_and_try, move_to_free_place, open_real_file, save, save_if, swap,
    with_patience,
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
    let result: io::Result<()> = with_patience(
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

/// A disk that cannot exchange two files goes the second way.
#[test]
fn two_files_change_places_and_none_is_lost() -> Outcome {
    let two_steps =
        |new: &Path, target: &Path, aside: &Path| set_aside(new, target, aside, move_to_free_place);
    for way in [swap, two_steps] {
        let folder = tempfile::tempdir()?;
        let [new, target, aside] = ["new", "target", "aside"].map(|name| folder.path().join(name));
        fs::write(&new, "new")?;
        fs::write(&target, "old")?;
        let old = way(&new, &target, &aside).old?;
        assert_eq!(fs::read(&target)?, b"new");
        assert_eq!(fs::read(&old)?, b"old");
        assert_eq!(folder.path().read_dir()?.count(), 2);
        // Without a new file the old one stays where it is.
        fs::remove_file(&old)?;
        assert!(way(&new, &target, &aside).old.is_err());
        assert_eq!(fs::read(&target)?, b"new");
        // And without an old one nothing moves.
        fs::write(&new, "newer")?;
        fs::remove_file(&target)?;
        let nothing = way(&new, &target, &aside).old;
        let is_told = nothing.is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        assert!(is_told);
        assert_eq!(fs::read(&new)?, b"newer");
    }
    Ok(())
}

/// Few disks let an editor save under the old name in that moment, so this stands for them.
#[test]
fn what_an_editor_saves_while_two_files_change_places_is_told() -> Outcome {
    for has_new in [true, false] {
        let folder = tempfile::tempdir()?;
        let [new, target, aside] = ["new", "target", "aside"].map(|name| folder.path().join(name));
        fs::write(&target, "old")?;
        if has_new {
            fs::write(&new, "new")?;
        }
        let Swapped { old, beside } = set_aside(&new, &target, &aside, |from, to| {
            move_to_free_place(from, to)?;
            Ok(Some(from.with_extension("saved")))
        });
        // Without a new file the old one goes back, and that is a move too.
        assert_eq!(old.is_ok(), has_new);
        let second = if has_new { &new } else { &aside };
        let expected = [&target, second].map(|path| path.with_extension("saved"));
        assert_eq!(beside, expected);
    }
    Ok(())
}

fn is_taken<T>(answer: io::Result<T>) -> bool {
    answer.is_err_and(|error| error.kind() == io::ErrorKind::AlreadyExists)
}

#[test]
fn a_taken_name_is_never_replaced() -> Outcome {
    let folder = tempfile::tempdir()?;
    let [from, to] = ["from", "to"].map(|name| folder.path().join(name));
    fs::write(&from, "from")?;
    fs::write(&to, "to")?;
    assert!(is_taken(move_to_free_place(&from, &to)));
    let copied = copy_to_new_file(&from, &to, || true);
    assert!(is_taken(copied));
    assert_eq!(
        (fs::read(&from)?, fs::read(&to)?),
        (b"from".into(), b"to".into())
    );
    fs::remove_file(&to)?;
    move_to_free_place(&from, &to)?;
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
    let old = swap(&new, &target, &aside).old?;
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

#[test]
fn a_file_moves_to_a_free_place_only() -> io::Result<()> {
    let folder = tempfile::tempdir()?;
    let (from, to) = (folder.path().join("from"), folder.path().join("to"));
    fs::write(&from, "one")?;
    move_to_free_place(&from, &to)?;
    assert!(!from.exists());
    fs::write(&from, "two")?;
    assert!(is_taken(move_to_free_place(&from, &to)));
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
    move_to_free_place(&link, &to)?;
    assert_eq!(fs::read_link(&to)?, std::path::Path::new("nowhere"));
    fs::write(&link, "a file")?;
    assert!(is_taken(move_to_free_place(&link, &to)));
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

/// An editor makes its file at any moment, also between a look at the place and the move there.
#[cfg(unix)]
#[test]
fn the_old_name_goes_back_without_replacing_anything() -> io::Result<()> {
    use super::free::settle_old_name;
    let folder = tempfile::tempdir()?;
    let path = |name: &str| folder.path().join(name);
    let (from, aside, moved) = (path("scene"), path("scene 1"), path("moved"));
    fs::write(&moved, "one")?;
    let start = std::sync::Barrier::new(2);
    for round in 0..4_000 {
        fs::write(&aside, "two")?;
        let saved = std::thread::scope(|scope| {
            let editor = scope.spawn(|| {
                start.wait();
                for _ in 0..round % 60 {
                    std::hint::spin_loop();
                }
                fs::File::create_new(&from).is_ok()
            });
            start.wait();
            settle_old_name(&from, aside.clone(), &moved);
            editor.join().unwrap_or(false)
        });
        // The new file is empty, so nothing else has this length there.
        if saved {
            assert_eq!(fs::read(&from)?, b"", "{round}");
            assert_eq!(fs::read(&aside)?, b"two", "{round}");
            fs::remove_file(&aside)?;
        } else {
            assert_eq!(fs::read(&from)?, b"two", "{round}");
        }
        fs::remove_file(&from)?;
    }
    Ok(())
}

/// An editor saves under the old name, just after the file got its second one, and perhaps once more.
#[cfg(unix)]
#[test]
fn a_file_that_is_saved_under_the_old_name_stays() -> io::Result<()> {
    use super::free::{old_name_aside, settle_old_name};
    for saves in 0..=2 {
        let folder = tempfile::tempdir()?;
        let path = |name: &str| folder.path().join(name);
        let (from, to) = (path("scene.ron"), path("to"));
        let save = |text: &str| {
            fs::write(path("saved"), text)?;
            fs::rename(path("saved"), &from)
        };
        fs::write(&from, "one")?;
        fs::hard_link(&from, &to)?;
        fs::write(path("scene 1.ron"), "another")?;
        if saves > 0 {
            save("two")?;
        }
        let aside = old_name_aside(&from).ok_or(io::ErrorKind::NotFound)?;
        assert_eq!(aside, path("scene 2.ron"), "everybody can see it");
        if saves > 1 {
            save("three")?;
        }
        let beside = settle_old_name(&from, aside, &to);
        assert_eq!(fs::read(&to)?, b"one");
        assert_eq!(fs::read(path("scene 1.ron"))?, b"another");
        match saves {
            0 => assert!(beside.is_none() && !from.exists()),
            1 => assert!(beside.is_none() && fs::read(&from)? == b"two"),
            _ => {
                assert_eq!(fs::read(&from)?, b"three");
                assert_eq!(fs::read(beside.ok_or(io::ErrorKind::NotFound)?)?, b"two");
            }
        }
        assert_eq!(folder.path().read_dir()?.count(), 2 + saves.min(2));
    }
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
