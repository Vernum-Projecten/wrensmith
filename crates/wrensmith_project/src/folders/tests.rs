// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use super::{Build, Folders, Surroundings, System};

fn surroundings(system: System, home: Option<&str>, variables: &[(&str, &str)]) -> Surroundings {
    Surroundings {
        system,
        home: home.map(PathBuf::from),
        temporary: PathBuf::from("/tmp"),
        variables: variables
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).into()))
            .collect(),
    }
}

fn check(folders: &Folders, settings: &str, data: &str, cache: &str, logs: &str) {
    // `join` writes the separator of the system that runs the test.
    let same = |found: &Path, wanted: &str| {
        let plain = |text: &str| text.replace('\\', "/");
        assert_eq!(plain(&found.display().to_string()), plain(wanted));
    };
    same(folders.settings(), settings);
    same(folders.data(), data);
    same(folders.cache(), cache);
    same(folders.logs(), logs);
}

const WINDOWS: [(&str, &str); 2] = [
    ("APPDATA", r"D:\Users\ann\Roaming"),
    ("LOCALAPPDATA", r"D:\Users\ann\Local"),
];

#[test]
fn windows_uses_the_two_folders_for_app_data() {
    let around = surroundings(System::Windows, Some(r"C:\Users\ann"), &WINDOWS);
    check(
        &Folders::find(Build::Release, &around).unwrap(),
        r"D:\Users\ann\Roaming\Wrensmith",
        r"D:\Users\ann\Local\Wrensmith\data",
        r"D:\Users\ann\Local\Wrensmith\cache",
        r"D:\Users\ann\Local\Wrensmith\logs",
    );
    check(
        &Folders::find(Build::Development, &around).unwrap(),
        r"D:\Users\ann\Roaming\Wrensmith Dev",
        r"D:\Users\ann\Local\Wrensmith Dev\data",
        r"D:\Users\ann\Local\Wrensmith Dev\cache",
        r"D:\Users\ann\Local\Wrensmith Dev\logs",
    );
}

#[test]
fn windows_finds_the_folders_without_their_variables() {
    let around = surroundings(
        System::Windows,
        Some(r"C:\Users\ann"),
        &[("APPDATA", ""), ("LOCALAPPDATA", "Local")],
    );
    check(
        &Folders::find(Build::Release, &around).unwrap(),
        r"C:\Users\ann\AppData\Roaming\Wrensmith",
        r"C:\Users\ann\AppData\Local\Wrensmith\data",
        r"C:\Users\ann\AppData\Local\Wrensmith\cache",
        r"C:\Users\ann\AppData\Local\Wrensmith\logs",
    );
}

#[test]
fn macos_uses_the_library_and_no_variables() {
    let around = surroundings(
        System::MacOs,
        Some("/Users/ann"),
        &[("XDG_CONFIG_HOME", "/elsewhere")],
    );
    check(
        &Folders::find(Build::Release, &around).unwrap(),
        "/Users/ann/Library/Application Support/eu.wrensmith.Wrensmith",
        "/Users/ann/Library/Application Support/eu.wrensmith.Wrensmith/data",
        "/Users/ann/Library/Caches/eu.wrensmith.Wrensmith",
        "/Users/ann/Library/Logs/Wrensmith",
    );
    check(
        &Folders::find(Build::Development, &around).unwrap(),
        "/Users/ann/Library/Application Support/eu.wrensmith.Wrensmith.Dev",
        "/Users/ann/Library/Application Support/eu.wrensmith.Wrensmith.Dev/data",
        "/Users/ann/Library/Caches/eu.wrensmith.Wrensmith.Dev",
        "/Users/ann/Library/Logs/Wrensmith Dev",
    );
}

#[test]
fn linux_uses_the_xdg_folders() {
    let around = surroundings(
        System::Linux,
        None,
        &[
            ("XDG_CONFIG_HOME", "/xdg/config"),
            ("XDG_DATA_HOME", "/xdg/data"),
            ("XDG_CACHE_HOME", "/xdg/cache"),
            ("XDG_STATE_HOME", "/xdg/state"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ],
    );
    let folders = Folders::find(Build::Release, &around).unwrap();
    check(
        &folders,
        "/xdg/config/wrensmith",
        "/xdg/data/wrensmith",
        "/xdg/cache/wrensmith",
        "/xdg/state/wrensmith/logs",
    );
    assert_eq!(folders.runtime(), Some(Path::new("/run/user/1000")));
}

#[test]
fn linux_ignores_variables_that_are_empty_or_relative() {
    let around = surroundings(
        System::Linux,
        Some("/home/ann"),
        &[
            ("XDG_CONFIG_HOME", ""),
            ("XDG_DATA_HOME", "data"),
            ("XDG_CACHE_HOME", "./cache"),
            ("XDG_STATE_HOME", "~/state"),
            ("XDG_RUNTIME_DIR", "run"),
        ],
    );
    let folders = Folders::find(Build::Development, &around).unwrap();
    check(
        &folders,
        "/home/ann/.config/wrensmith-dev",
        "/home/ann/.local/share/wrensmith-dev",
        "/home/ann/.cache/wrensmith-dev",
        "/home/ann/.local/state/wrensmith-dev/logs",
    );
    assert_eq!(folders.runtime(), None);
}

#[test]
fn an_unknown_home_folder_is_an_error() {
    for (system, home) in [
        (System::Windows, None),
        (System::Windows, Some("/home/ann")),
        (System::MacOs, None),
        (System::MacOs, Some("")),
        (System::Linux, None),
        (System::Linux, Some("ann")),
    ] {
        let around = surroundings(system, home, &[]);
        assert!(Folders::find(Build::Release, &around).is_err(), "{home:?}");
    }
}

#[test]
fn only_the_variables_of_the_rules_are_kept() {
    let around = Surroundings::gather(
        System::Linux,
        Some("/home/ann".into()),
        "/tmp".into(),
        |name| match name {
            "XDG_DATA_HOME" => Some("/data".into()),
            "XDG_CACHE_HOME" => None,
            name if name.starts_with("XDG_") || name.ends_with("APPDATA") => Some("".into()),
            name => panic!("{name} is nobody's business"),
        },
    );
    assert!(!around.variables.contains_key("XDG_CACHE_HOME"));
    let folders = Folders::find(Build::Release, &around).unwrap();
    assert_eq!(folders.data(), Path::new("/data/wrensmith"));
    assert_eq!(folders.temporary(), Path::new("/tmp"));
}
