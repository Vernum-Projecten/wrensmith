// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The commit that the app is made from, and whether its files differ from that commit.

use std::path::{Path, PathBuf};

/// What of a crate ends up in the app. Tests and examples do not.
const PARTS: [&str; 7] = [
    "Cargo.toml",
    "build",
    "fonts",
    "helper",
    "locales",
    "src",
    "templates",
];

/// The source of the app as Git knows it.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Commit {
    pub(crate) id: String,
    /// Whether a file of the app differs from the commit, or is new.
    pub(crate) is_changed: bool,
}

/// Returns the commit of the crate in `folder`, whose files are `parts`.
pub(crate) fn commit(folder: &Path, parts: &[PathBuf]) -> Option<Commit> {
    // Source without its own .git folder can stand inside another repository.
    if git(folder, &["rev-parse", "--show-prefix"])? != "crates/wrensmith/" {
        return None;
    }
    // Without a number, a setting of the person decides how long it is.
    let id = git(folder, &["rev-parse", "--short=7", "HEAD"])?;
    let mut status = vec!["--no-optional-locks", "status", "--porcelain", "--"];
    status.extend(parts.iter().filter_map(|part| part.to_str()));
    let is_changed = !git(folder, &status)?.is_empty();
    Some(Commit { id, is_changed })
}

/// Returns the files and folders of all crates that end up in the app.
pub(crate) fn parts(folder: &Path) -> Vec<PathBuf> {
    let mut parts = vec![PathBuf::from("../../Cargo.toml"), "../../Cargo.lock".into()];
    let crates = std::fs::read_dir(folder.join("..")).into_iter().flatten();
    for name in crates.flatten().map(|entry| entry.file_name()) {
        let of_the_crate = PARTS.map(|part| Path::new("..").join(&name).join(part));
        parts.extend(of_the_crate);
    }
    // Cargo runs the script every time when a file it watches does not exist.
    parts.retain(|part| folder.join(part).exists());
    parts.sort();
    parts
}

#[expect(
    clippy::disallowed_types,
    reason = "a build script runs before the app exists"
)]
pub(crate) fn git(folder: &Path, arguments: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .args(arguments)
        .current_dir(folder)
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}
