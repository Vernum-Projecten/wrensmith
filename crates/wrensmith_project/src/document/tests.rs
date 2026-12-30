// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::cell::Cell;
use std::error::Error;
use std::fs;

use toml_edit::{DocumentMut, value};

use super::change::Before;
use super::formats::{PROJECT, SETTINGS, WINDOWS};
use super::{BrokenReason, ChangeError, Format, Found, LARGEST, change, nothing_is_there, read};
use crate::save::Access;

type Outcome = Result<(), Box<dyn Error>>;

/// A kind of file that is at version 3. Version 2 renamed `size`, and 3 made it a percentage.
const THIRD: Format = Format {
    needs: None,
    upgrades: &[
        |document| {
            if let Some(size) = document.remove("size") {
                document.insert("scale", size);
            }
        },
        |document| {
            let scale = document.get("scale").and_then(toml_edit::Item::as_integer);
            if let Some(scale) = scale {
                document.insert("scale", value(scale * 100));
            }
        },
    ],
};

#[expect(clippy::unnecessary_wraps, reason = "it has the form of an edit")]
fn add_name(document: &mut DocumentMut) -> Result<(), String> {
    document.insert("name", value("new"));
    Ok(())
}

#[test]
fn an_older_file_is_upgraded_after_a_backup() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    for (number, old, new) in [
        (
            1,
            "version = 1 # mine\nsize = 2\nother = true\n",
            "version = 3 # mine\nother = true\nscale = 200\nname = \"new\"\n",
        ),
        (
            2,
            "version = 2\nscale = 3\n",
            "version = 3\nscale = 300\nname = \"new\"\n",
        ),
    ] {
        fs::write(&path, old)?;
        let changed = change(&path, THIRD, Access::OnlyUser, &add_name)?;
        assert_eq!(fs::read_to_string(&path)?, new);
        let backup = changed.backup.ok_or("no backup")?;
        assert_eq!(
            backup,
            folder.path().join(format!("a.version-{number}-1.toml"))
        );
        assert_eq!(fs::read_to_string(backup)?, old);
    }
    Ok(())
}

#[test]
fn a_file_without_a_version_is_the_first_version() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "size = 1\n")?;
    change(&path, THIRD, Access::OnlyUser, &add_name)?;
    let new = fs::read_to_string(&path)?;
    assert_eq!(new, "scale = 100\nversion = 3\nname = \"new\"\n");
    Ok(())
}

#[test]
fn reading_an_older_file_upgrades_in_memory_only() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "version = 1\nsize = 2\n")?;
    let Found::Usable(usable) = read(&path, THIRD) else {
        return Err("the file was not usable".into());
    };
    assert_eq!(usable.document["scale"].as_integer(), Some(200));
    assert_eq!(fs::read_to_string(&path)?, "version = 1\nsize = 2\n");
    assert_eq!(fs::read_dir(folder.path())?.count(), 1);
    Ok(())
}

#[test]
fn a_newer_file_is_refused_and_not_written() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "version = 4\n")?;
    assert!(matches!(read(&path, THIRD), Found::Newer { version: 4 }));
    let refused = change(&path, THIRD, Access::OnlyUser, &add_name);
    let expected = matches!(
        refused,
        Err(ChangeError::Newer {
            found: 4,
            known: 3,
            ..
        })
    );
    assert!(expected);
    assert_eq!(fs::read_to_string(&path)?, "version = 4\n");
    assert_eq!(fs::read_dir(folder.path())?.count(), 1);
    Ok(())
}

#[test]
fn a_change_by_someone_else_at_the_same_moment_stays() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "version = 1\n")?;
    let first = Cell::new(true);
    change(&path, SETTINGS, Access::OnlyUser, &|document| {
        // The other program saves after we read the file and before we write it.
        if first.replace(false) {
            fs::write(&path, "version = 1\ntheirs = true\n").map_err(|error| error.to_string())?;
        }
        add_name(document)
    })?;
    let new = fs::read_to_string(&path)?;
    assert_eq!(new, "version = 1\ntheirs = true\nname = \"new\"\n");
    Ok(())
}

#[test]
fn a_file_that_never_stops_changing_is_an_error() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    let count = Cell::new(0);
    let result = change(&path, SETTINGS, Access::OnlyUser, &|document| {
        count.set(count.get() + 1);
        let theirs = format!("count = {}\n", count.get());
        fs::write(&path, theirs).map_err(|error| error.to_string())?;
        add_name(document)
    });
    assert!(matches!(result, Err(ChangeError::Contested(_))));
    assert!(fs::read_to_string(&path)?.starts_with("count = "));
    Ok(())
}

#[test]
fn what_is_broken_names_its_line_and_repeats_nothing() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "a = 1\n\nsecret = \"hunter2\n")?;
    let Found::Broken { reason, .. } = read(&path, SETTINGS) else {
        return Err("the file was usable".into());
    };
    assert!(matches!(reason, BrokenReason::Syntax { line: 3, .. }));
    let shown = format!("{reason} {reason:?}");
    assert!(!shown.contains("secret") && !shown.contains("hunter2"));

    fs::write(&path, [0xff, 0xfe, 0x00])?;
    let found = read(&path, SETTINGS);
    let not_text = matches!(
        found,
        Found::Broken {
            reason: BrokenReason::NotText(_),
            ..
        }
    );
    assert!(not_text);
    for version in ["0", "-1", "\"1\"", "1.0", "{}"] {
        fs::write(&path, format!("version = {version}\n"))?;
        let found = read(&path, SETTINGS);
        let wrong_version = matches!(
            found,
            Found::Broken {
                reason: BrokenReason::Version,
                ..
            }
        );
        assert!(wrong_version, "{version}");
    }
    Ok(())
}

#[test]
fn a_file_that_is_too_large_or_no_file_is_unreadable() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::File::create(&path)?.set_len(LARGEST + 1)?;
    assert!(matches!(read(&path, SETTINGS), Found::Unreadable(_)));
    let folder = folder.path();
    assert!(matches!(read(folder, SETTINGS), Found::Unreadable(_)));
    Ok(())
}

#[test]
fn starting_again_leaves_one_copy_of_what_was_replaced() -> Outcome {
    for (theirs, copy) in [
        ("version = 1\ncount = ", "a.version-1-1.toml"),
        ("broken ", "a.broken-1.toml"),
    ] {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("a.toml");
        fs::write(&path, format!("{theirs}0"))?;
        let count = Cell::new(0);
        let changed = change(&path, THIRD, Access::OnlyUser, &|document| {
            // Someone else saves three times, each time after we read the file.
            if count.get() < 3 {
                count.set(count.get() + 1);
                let theirs = format!("{theirs}{}", count.get());
                fs::write(&path, theirs).map_err(|error| error.to_string())?;
            }
            add_name(document)
        })?;
        assert_eq!(fs::read_dir(folder.path())?.count(), 2);
        let kept = folder.path().join(copy);
        assert_eq!(changed.backup.or(changed.set_aside), Some(kept.clone()));
        assert_eq!(fs::read_to_string(kept)?, format!("{theirs}3"));
    }
    Ok(())
}

/// Someone saves just after the copy was made, so the copy is not of what will be replaced.
#[test]
fn a_copy_of_the_wrong_contents_goes_away_again() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "broken")?;
    let before = Before::read(&path, THIRD, Access::OnlyUser)?;
    let mut copy = None;
    let mut looks = [true, false].into_iter();
    let go_on = before.last_look(&path, &mut copy, || Ok(looks.next() == Some(true)))?;
    assert!(!go_on && copy.is_none());
    assert_eq!(looks.next(), None);
    assert_eq!(fs::read_dir(folder.path())?.count(), 1);
    Ok(())
}

/// On Windows another program can hold the file, and then the last look comes several times.
#[test]
fn looking_again_makes_no_second_copy() -> Outcome {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("a.toml");
    fs::write(&path, "broken")?;
    let before = Before::read(&path, THIRD, Access::OnlyUser)?;
    let mut copy = None;
    for _ in 0..3 {
        assert!(before.last_look(&path, &mut copy, || Ok(true))?);
        assert_eq!(fs::read_dir(folder.path())?.count(), 2);
    }
    assert!(!before.last_look(&path, &mut copy, || Ok(false))?);
    assert_eq!(fs::read_dir(folder.path())?.count(), 1);
    Ok(())
}

/// Each number stands in files of users. It goes up together with a new upgrade.
#[test]
fn each_kind_of_file_has_its_own_version() {
    assert_eq!(SETTINGS.current(), 1);
    assert_eq!(PROJECT.current(), 1);
    assert_eq!(WINDOWS.current(), 1);
}

#[test]
fn a_file_in_place_of_the_folder_is_an_error_on_every_system() -> Outcome {
    let around = tempfile::tempdir()?;
    let folder = around.path().join("settings");
    // Nothing is there yet, however many folders are missing.
    nothing_is_there(&folder.join("a.toml"))?;
    nothing_is_there(&folder.join("deep/er/a.toml"))?;
    fs::write(&folder, "in the way")?;
    for path in ["a.toml", "deep/er/a.toml"] {
        let path = folder.join(path);
        let kind = nothing_is_there(&path).map_err(|error| error.kind());
        assert_eq!(kind, Err(std::io::ErrorKind::NotADirectory));
        assert!(matches!(read(&path, SETTINGS), Found::Unreadable(_)));
    }
    Ok(())
}
