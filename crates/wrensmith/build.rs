// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells the app which commit it is made from, when, and with which Bevy and GPUI Kit. It also gives
//! our fonts their own name.
//!
//! What cannot be found is left out, and the app shows it as not known. The script runs
//! again after a commit and after a change of the source.

#[path = "build/commit.rs"]
mod commit;
#[path = "build/fonts.rs"]
mod fonts;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

use commit::Commit;

const LOCK_FILE: &str = "../../Cargo.lock";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let commit = find_the_commit();
    tell("WRENSMITH_BUILD_TIME", build_time(commit.as_ref()));
    if let Some(commit) = commit {
        tell("WRENSMITH_COMMIT", Some(commit.id));
        tell("WRENSMITH_CHANGED", commit.is_changed.then(|| "1".into()));
    }
    tell("WRENSMITH_BEVY", locked_version("bevy"));
    tell("WRENSMITH_GPUI_KIT", locked_version("gpui-kit"));
    if let Err(error) = fonts::write() {
        println!("cargo::error=the fonts could not be made: {error}");
    }
    windows_icon();
}

fn tell(name: &str, value: Option<String>) {
    if let Some(value) = value {
        println!("cargo::rustc-env={name}={value}");
    }
}

fn find_the_commit() -> Option<Commit> {
    let folder = Path::new(".");
    for name in ["HEAD", "logs/HEAD"] {
        // Cargo runs the script every time when a file it watches does not exist.
        if let Some(path) = commit::git(folder, &["rev-parse", "--git-path", name])
            && Path::new(&path).exists()
        {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    let parts = commit::parts(folder);
    for part in &parts {
        println!("cargo::rerun-if-changed={}", part.display());
    }
    commit::commit(folder, &parts)
}

/// Returns the seconds since 1970, which are those of the commit when nothing changed after it.
///
/// So two builds of one commit have the same time. Who builds can also give one:
/// <https://reproducible-builds.org/specs/source-date-epoch/>.
fn build_time(commit: Option<&Commit>) -> Option<String> {
    if let Ok(given) = env::var("SOURCE_DATE_EPOCH") {
        return Some(given);
    }
    let unchanged = commit.filter(|commit| !commit.is_changed);
    unchanged.map(|commit| commit.time.clone()).or_else(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        Some(now.as_secs().to_string())
    })
}

fn locked_version(name: &str) -> Option<String> {
    let lock = fs::read_to_string(LOCK_FILE).ok()?;
    let mut lines = lock.lines();
    lines.find(|line| *line == format!("name = \"{name}\""))?;
    let version = lines.next()?.strip_prefix("version = \"")?;
    Some(version.strip_suffix('"')?.to_owned())
}

#[cfg(windows)]
fn windows_icon() {
    let result = embed_resource::compile("windows.rc", embed_resource::NONE).manifest_required();
    if let Err(error) = result {
        println!("cargo::error=the icon could not be put in the program: {error}");
    }
}

#[cfg(not(windows))]
fn windows_icon() {}
