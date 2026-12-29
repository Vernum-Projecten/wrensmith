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

use super::{BrokenReason, ChangeError, Format, Found, LARGEST, change, read};
use crate::save::Access;

type Outcome = Result<(), Box<dyn Error>>;

/// A kind of file that is at version 3. Version 2 renamed `size`, and 3 made it a percentage.
const THIRD: Format = Format {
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
    change(&path, Format::FIRST, Access::OnlyUser, &|document| {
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
    let result = change(&path, Format::FIRST, Access::OnlyUser, &|document| {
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
    let Found::Broken { reason, .. } = read(&path, Format::FIRST) else {
        return Err("the file was usable".into());
    };
    assert!(matches!(reason, BrokenReason::Syntax { line: 3, .. }));
    let shown = format!("{reason} {reason:?}");
    assert!(!shown.contains("secret") && !shown.contains("hunter2"));

    fs::write(&path, [0xff, 0xfe, 0x00])?;
    let found = read(&path, Format::FIRST);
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
        let found = read(&path, Format::FIRST);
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
    assert!(matches!(read(&path, Format::FIRST), Found::Unreadable(_)));
    let folder = folder.path();
    assert!(matches!(read(folder, Format::FIRST), Found::Unreadable(_)));
    Ok(())
}
