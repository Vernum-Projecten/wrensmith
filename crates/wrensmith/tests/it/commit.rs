// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The build script names the commit of the app in the same way on every computer.

#[path = "../../build/commit.rs"]
mod script;

use std::fs;
use std::path::Path;

use script::{commit, git, parts};

/// Makes a repository with one crate, whose person wants long names of commits.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn repository(root: &Path) {
    fs::create_dir_all(root.join("crates/wrensmith/src")).unwrap();
    fs::create_dir_all(root.join("crates/wrensmith/tests")).unwrap();
    fs::write(root.join("Cargo.toml"), "").unwrap();
    fs::write(root.join("crates/wrensmith/src/lib.rs"), "").unwrap();
    git(root, &["init", "--quiet"]).unwrap();
    git(root, &["config", "core.abbrev", "20"]).unwrap();
    git(root, &["add", "."]).unwrap();
    let person = ["-c", "user.name=A", "-c", "user.email=a@example.com"];
    let how = ["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "a"];
    git(root, &[&person[..], &how].concat()).unwrap();
}

#[test]
fn a_commit_is_as_long_on_every_computer_and_says_when_the_source_changed() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    repository(root);
    let folder = root.join("crates/wrensmith");
    let read = || commit(&folder, &parts(&folder)).unwrap();

    let clean = read();
    assert_eq!(clean.id.len(), 7, "{clean:?}");
    assert!(!clean.is_changed);

    // A test is no part of the app.
    fs::write(folder.join("tests/new.rs"), "").unwrap();
    assert_eq!(read(), clean);

    let source = folder.join("src/lib.rs");
    fs::write(&source, "// changed").unwrap();
    assert!(read().is_changed);
    fs::write(&source, "").unwrap();
    assert_eq!(read(), clean);

    fs::write(folder.join("src/new.rs"), "").unwrap();
    assert!(read().is_changed, "a new file counts too");
}

#[test]
fn source_inside_another_repository_has_no_commit() {
    let root = tempfile::tempdir().unwrap();
    let inside = root.path().join("vendor/wrensmith");
    repository(root.path());
    fs::create_dir_all(&inside).unwrap();
    assert_eq!(commit(&inside, &[]), None);
}
