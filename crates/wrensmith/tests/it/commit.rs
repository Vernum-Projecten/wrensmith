// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The build script names the commit of the app in the same way on every computer.

#[path = "../../build/commit.rs"]
mod script;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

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
    git(root, &["config", "log.showSignature", "true"]).unwrap();

    let clean = read();
    assert_eq!(clean.id.len(), 7, "{clean:?}");
    assert!(!clean.is_changed);
    // Two builds of one commit have to show the same day.
    assert!(clean.time.parse::<u64>().unwrap() > 0, "{clean:?}");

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

/// Returns the files that the code of `folder` puts into a program.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn put_in(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            put_in(&path, found);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            for before in ["include_bytes!(\"", "include_str!(\""] {
                let names = text.split(before).skip(1);
                let names = names.filter_map(|rest| rest.split_once('"'));
                found.extend(names.map(|(name, _)| folder.join(name)));
            }
        }
    }
}

#[test]
fn every_file_that_goes_into_the_app_counts() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let parts = parts(folder).into_iter();
    let parts: Vec<_> = parts
        .map(|part| folder.join(part).canonicalize().unwrap())
        .collect();
    let mut found = Vec::new();
    for of_a_crate in fs::read_dir(folder.join("..")).unwrap() {
        for entry in fs::read_dir(of_a_crate.unwrap().path()).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            // What somebody runs to look at the app, and never what a person downloads.
            if ["tests", "examples", "proptest-regressions", ".DS_Store"]
                .map(OsStr::new)
                .contains(&&*name)
            {
                continue;
            }
            if entry.path().is_dir() {
                put_in(&entry.path(), &mut found);
            } else if name == "windows.rc" {
                let text = fs::read_to_string(entry.path()).unwrap();
                let icon = text.split('"').nth(1).unwrap();
                found.push(folder.join(icon));
            }
            found.push(entry.path());
        }
    }
    assert!(
        found.iter().any(|file| file.ends_with("icon.svg")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|file| file.ends_with("icon.ico")),
        "{found:?}"
    );
    for file in found {
        let file = file.canonicalize().unwrap();
        // A test inside the source reads these, and no program has them.
        if file.components().any(|part| part.as_os_str() == "tests") {
            continue;
        }
        assert!(
            parts.iter().any(|part| file.starts_with(part)),
            "{file:?} goes into the app"
        );
    }
}

#[test]
fn a_build_script_and_the_icon_count_as_a_change() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    repository(root);
    let folder = root.join("crates/wrensmith");
    fs::create_dir_all(root.join("docs/design/brand")).unwrap();
    for name in [
        "build.rs",
        "windows.rc",
        "../../docs/design/brand/icon.ico",
        "../../rust-toolchain.toml",
    ] {
        let file = folder.join(name);
        fs::write(&file, "").unwrap();
        assert!(
            commit(&folder, &parts(&folder)).unwrap().is_changed,
            "{name}"
        );
        fs::remove_file(&file).unwrap();
        assert!(
            !commit(&folder, &parts(&folder)).unwrap().is_changed,
            "{name}"
        );
    }
}

#[test]
fn source_inside_another_repository_has_no_commit() {
    let root = tempfile::tempdir().unwrap();
    let inside = root.path().join("vendor/wrensmith");
    repository(root.path());
    fs::create_dir_all(&inside).unwrap();
    assert_eq!(commit(&inside, &[]), None);
}
