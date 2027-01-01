// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The build script names the commit of the app in the same way on every computer.

#[path = "../../build/commit.rs"]
mod script;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use script::{Commit, commit, git, parts, time_of};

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

/// CI builds each commit on three systems, and each of them has to agree with Git here. Then the day in About
/// is the same in all builds of one commit.
#[test]
fn this_build_has_the_time_of_its_commit() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let built = [
        option_env!("WRENSMITH_COMMIT"),
        option_env!("WRENSMITH_BUILD_TIME"),
    ];
    let now = commit(folder, &parts(folder));
    let is_given = std::env::var_os("SOURCE_DATE_EPOCH").is_some();
    // A test that looks at nothing must not pass there.
    if std::env::var_os("CI").is_some() {
        assert!(now.as_ref().is_some_and(|now| !now.is_changed) && !is_given);
    }
    // A copy without Git, a change of today and a time from outside have another answer.
    if let Some(now) = now.filter(|now| !now.is_changed && !is_given) {
        assert_eq!(built, [Some(now.id.as_str()), Some(now.time.as_str())]);
    }
}

#[test]
fn only_a_number_from_outside_takes_the_place_of_the_time_of_the_commit() {
    let of = |is_changed| Commit {
        id: "0123456".into(),
        time: "1700000000".into(),
        is_changed,
    };
    assert_eq!(time_of(None, Some(&of(false)), 9), 1_700_000_000);
    assert_eq!(time_of(None, Some(&of(true)), 9), 9);
    assert_eq!(time_of(None, None, 9), 9);
    assert_eq!(time_of(Some("5"), Some(&of(false)), 9), 5);
    assert_eq!(time_of(Some("5"), Some(&of(true)), 9), 5);
    let odd = [
        "",
        "abc",
        "-1",
        "+5",
        " 5",
        "5\ncargo::rustc-env=A=b",
        "99999999999999999999",
    ];
    for given in odd {
        assert_eq!(
            time_of(Some(given), Some(&of(false)), 9),
            1_700_000_000,
            "{given:?}"
        );
    }
}

/// With this setting Git writes what it thinks of a signature before the time.
#[cfg(unix)]
#[test]
fn a_signed_commit_has_only_its_time() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let signs = root.path().join("signs");
    let root = root.path().join("project");
    fs::create_dir_all(&root).unwrap();
    repository(&root);
    // Git sees an error when the program ends before it has read everything.
    let answers = "cat > /dev/null\ncase \"$*\" in\n*--verify*) echo 'Good signature' >&2;;\n\
                   *) echo '[GNUPG:] SIG_CREATED ' >&2; echo '-----BEGIN PGP SIGNATURE-----';;\nesac";
    fs::write(&signs, format!("#!/bin/sh\n{answers}\n")).unwrap();
    fs::set_permissions(&signs, fs::Permissions::from_mode(0o755)).unwrap();
    git(&root, &["config", "gpg.program", signs.to_str().unwrap()]).unwrap();
    git(&root, &["config", "log.showSignature", "true"]).unwrap();
    let person = ["-c", "user.name=A", "-c", "user.email=a@example.com"];
    let how = ["commit", "--quiet", "--allow-empty", "-S", "-m", "b"];
    git(&root, &[&person[..], &how].concat()).unwrap();
    let shown = git(&root, &["log", "-1", "--format=%ct"]).unwrap();
    assert!(shown.contains("Good signature"), "{shown}");
    let folder = root.join("crates/wrensmith");
    let time = commit(&folder, &parts(&folder)).unwrap().time;
    assert!(time.parse::<u64>().is_ok(), "{time}");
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
            // What is for working on the app, and never what a person downloads.
            if [
                "tests",
                "examples",
                "proptest-regressions",
                "CLAUDE.md",
                ".DS_Store",
            ]
                .map(OsStr::new)
                .contains(&&*name)
            {
                continue;
            }
            // These go to crates.io with a library, and the code can still take one in.
            if ["README.md", "LICENSE-APACHE", "LICENSE-MIT"]
                .map(OsStr::new)
                .contains(&&*name)
            {
                continue;
            }
            if entry.path().is_dir() {
                put_in(&entry.path(), &mut found);
            } else if name == "windows.rc" {
                let text = fs::read_to_string(entry.path()).unwrap();
                let quoted = text.split('"').skip(1).step_by(2);
                let names = quoted.filter(|name| name.contains('/'));
                found.extend(names.map(|name| entry.path().with_file_name(name)));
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
    assert!(
        found
            .iter()
            .any(|file| file.ends_with("../wrensmith/build/version.rc")),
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
fn a_build_script_and_the_files_for_windows_count_as_a_change() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    repository(root);
    let folder = root.join("crates/wrensmith");
    fs::create_dir_all(root.join("docs/design/brand")).unwrap();
    fs::create_dir_all(folder.join("build")).unwrap();
    for name in [
        "build.rs",
        "windows.rc",
        "../../docs/design/brand/icon.ico",
        "build/version.rc",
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
