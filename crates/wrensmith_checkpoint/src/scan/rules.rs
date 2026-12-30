// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use wrensmith_project::trust::IgnoreRules;

/// Git reads files with rules that are far larger, and nobody writes one.
const LONGEST: u64 = 4 * 1024 * 1024;

/// The rules that say what Git ignores, with the ones that count most at the end.
#[derive(Debug)]
pub(super) struct Rules(Vec<Gitignore>);

impl Rules {
    /// Reads the rules that stand above and outside the project.
    pub(super) fn above(given: &IgnoreRules, project: &Path) -> Self {
        let outside = given.files.iter().map(|file| read(&given.top, file));
        let mut rules: Vec<Gitignore> = outside.flatten().collect();
        let mut above: Vec<PathBuf> = project
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(&given.top))
            .map(PathBuf::from)
            .collect();
        above.reverse();
        rules.extend(
            above
                .iter()
                .filter_map(|folder| read(folder, &folder.join(".gitignore"))),
        );
        Self(rules)
    }

    /// Adds the rules of a folder, and says how many there were before.
    pub(super) fn enter(&mut self, folder: &Path) -> usize {
        let before = self.0.len();
        self.0.extend(read(folder, &folder.join(".gitignore")));
        before
    }

    pub(super) fn leave(&mut self, before: usize) {
        self.0.truncate(before);
    }

    /// Says whether Git ignores a file or folder. Whoever asks went into no ignored folder.
    pub(super) fn ignore(&self, path: &Path, is_folder: bool) -> bool {
        for rules in self.0.iter().rev() {
            match rules.matched(path, is_folder) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => {}
            }
        }
        false
    }
}

/// Reads one file with rules. Git follows no link here.
fn read(folder: &Path, file: &Path) -> Option<Gitignore> {
    let found = file.symlink_metadata().ok()?;
    let is_global = !file.ends_with(".gitignore");
    if found.is_dir() || found.is_symlink() && !is_global {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(file)
        .and_then(|file| file.take(LONGEST).read_to_end(&mut bytes))
        .ok()?;
    let mut builder = GitignoreBuilder::new(folder);
    // Git asks the disk when it makes a repository, and these are the usual answers.
    builder
        .case_insensitive(cfg!(any(windows, target_os = "macos")))
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    for line in text.lines() {
        // NOTE: our own design; Git passes over a line that it cannot use, and says nothing either.
        drop(builder.add_line(None, line));
    }
    builder.build().ok()
}
