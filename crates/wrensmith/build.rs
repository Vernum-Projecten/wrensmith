// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells the app which commit it is made from, when, and with which Bevy and GPUI Kit. It also gives
//! our fonts their own name.
//!
//! What cannot be found is left out, and the app shows it as not known. The script runs
//! again after a commit or a change of branch, so the time belongs to that moment.

#[path = "build/fonts.rs"]
mod fonts;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

const LOCK_FILE: &str = "../../Cargo.lock";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=build");
    println!("cargo::rerun-if-changed={LOCK_FILE}");
    // The macro that puts the texts in the app does not tell Cargo which files it read.
    println!("cargo::rerun-if-changed=locales");
    println!("cargo::rerun-if-env-changed=SOURCE_DATE_EPOCH");
    tell("WRENSMITH_COMMIT", commit());
    tell("WRENSMITH_BUILD_TIME", build_time());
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

fn commit() -> Option<String> {
    // Source without its own .git folder can stand inside another repository.
    if git(&["rev-parse", "--show-prefix"])? != "crates/wrensmith/" {
        return None;
    }
    for name in ["HEAD", "logs/HEAD"] {
        // Cargo runs the script every time when a file it watches does not exist.
        if let Some(path) = git(&["rev-parse", "--git-path", name])
            && Path::new(&path).exists()
        {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    git(&["rev-parse", "--short", "HEAD"])
}

#[expect(
    clippy::disallowed_types,
    reason = "a build script runs before the app exists"
)]
fn git(arguments: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .args(arguments)
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}

/// Returns the seconds since 1970.
///
/// A fixed time gives the same program twice:
/// <https://reproducible-builds.org/specs/source-date-epoch/>.
fn build_time() -> Option<String> {
    env::var("SOURCE_DATE_EPOCH").ok().or_else(|| {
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
    println!("cargo::rerun-if-changed=windows.rc");
    println!("cargo::rerun-if-changed=../../docs/design/brand/icon.ico");
    let result = embed_resource::compile("windows.rc", embed_resource::NONE).manifest_required();
    if let Err(error) = result {
        println!("cargo::error=the icon could not be put in the program: {error}");
    }
}

#[cfg(not(windows))]
fn windows_icon() {}
