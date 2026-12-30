// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use glob::{MatchOptions, Pattern};

use super::manifest::{Manifest, Source};
use super::read::{self, FileProblem, FileProblemKind, WRITTEN};
use crate::path::ProjectRoot;

pub(super) const MANIFEST: &str = "Cargo.toml";

/// More packages than this are not looked at, so a strange project cannot keep us busy.
const MOST: usize = 2_000;

/// More folders than this are not compared with the patterns of a workspace.
const MOST_FOLDERS: usize = 20_000;

/// A package in the folder of the project.
#[derive(Debug)]
pub(super) struct Member {
    pub(super) manifest: Manifest,
    /// Whether Cargo sees it as a part of the opened workspace, or it is the opened package.
    pub(super) belongs: bool,
}

/// The local packages, by their folder seen from the project.
#[derive(Debug, Default)]
pub(super) struct Members {
    pub(super) packages: BTreeMap<PathBuf, Member>,
    /// Folders outside the project that its packages use, as they name them.
    pub(super) outside: Vec<PathBuf>,
    pub(super) problems: Vec<FileProblem>,
    /// Whether there was more than we look at.
    pub(super) incomplete: bool,
}

/// Finds the packages of a workspace and every local package that they use.
pub(super) fn find(root: &ProjectRoot, workspace: &Manifest) -> Members {
    let mut found = Members::default();
    let listed = workspace.workspace_list("members");
    let excluded = workspace.workspace_list("exclude");
    let mut waiting: VecDeque<(PathBuf, Reason)> = VecDeque::new();
    if workspace.name().is_some() {
        waiting.push_back((PathBuf::new(), Reason::Opened));
    }
    for pattern in &listed {
        for folder in expand(root, pattern, &mut found.incomplete) {
            waiting.push_back((folder, Reason::Listed));
        }
    }
    // What stands in for another crate is seen from the workspace.
    for replacement in workspace.replacements() {
        follow(Path::new(""), &replacement.source, &mut waiting, &mut found);
    }
    while let Some((folder, reason)) = waiting.pop_front() {
        if found.packages.contains_key(&folder) {
            continue;
        }
        if found.packages.len() >= MOST {
            found.incomplete = true;
            break;
        }
        let file = folder.join(MANIFEST);
        let manifest = match read::toml(root, &file, WRITTEN) {
            Ok(Some(document)) => Manifest::new(document),
            // A pattern also finds folders that hold no package, and Cargo passes over those.
            Ok(None)
                if reason == Reason::Listed && !listed.iter().any(|one| same(one, &folder)) =>
            {
                continue;
            }
            Ok(None) => {
                let kind = FileProblemKind::Missing;
                found.problems.push(FileProblem { file, kind });
                continue;
            }
            Err(kind) => {
                found.problems.push(FileProblem { file, kind });
                continue;
            }
        };
        for dependency in manifest.all_dependencies(workspace) {
            let from = if dependency.of_the_workspace {
                Path::new("")
            } else {
                &folder
            };
            follow(from, &dependency.source, &mut waiting, &mut found);
        }
        let is_excluded = starts_with_one(&folder, &excluded) && !starts_with_one(&folder, &listed);
        let belongs = reason == Reason::Opened || (workspace.is_workspace() && !is_excluded);
        found.packages.insert(folder, Member { manifest, belongs });
    }
    found.outside.sort();
    found.outside.dedup();
    found
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Reason {
    Opened,
    Listed,
    Used,
}

fn follow(
    from: &Path,
    source: &Source,
    waiting: &mut VecDeque<(PathBuf, Reason)>,
    found: &mut Members,
) {
    if let Source::Folder(named) = source {
        match read::inside(from, named) {
            Some(folder) => waiting.push_back((folder, Reason::Used)),
            None => found.outside.push(from.join(named)),
        }
    }
}

fn same(listed: &str, folder: &Path) -> bool {
    read::inside(Path::new(""), Path::new(listed)).is_some_and(|listed| listed == folder)
}

fn starts_with_one(folder: &Path, list: &[String]) -> bool {
    list.iter()
        .filter_map(|one| read::inside(Path::new(""), Path::new(one)))
        .any(|one| folder.starts_with(one))
}

/// Returns the folders that a pattern such as `crates/*` stands for.
///
/// Links are followed by [`ProjectRoot::resolve`] later, which refuses those that lead out.
fn expand(root: &ProjectRoot, pattern: &str, incomplete: &mut bool) -> Vec<PathBuf> {
    let Some(path) = read::inside(Path::new(""), Path::new(pattern)) else {
        return Vec::new();
    };
    let mut folders = vec![PathBuf::new()];
    let mut seen = 0_usize;
    for part in path.components() {
        let part = part.as_os_str().to_string_lossy();
        if !part.contains(['*', '?', '[']) {
            for folder in &mut folders {
                folder.push(part.as_ref());
            }
            continue;
        }
        let Ok(matching) = Pattern::new(&part) else {
            return Vec::new();
        };
        let everything_below = part == "**";
        let mut next = Vec::new();
        let mut waiting = VecDeque::from(folders);
        while let Some(folder) = waiting.pop_front() {
            if everything_below {
                next.push(folder.clone());
            }
            for name in folders_in(root, &folder) {
                seen = seen.saturating_add(1);
                if seen > MOST_FOLDERS {
                    *incomplete = true;
                    return next;
                }
                let inside = folder.join(&name);
                if everything_below {
                    waiting.push_back(inside);
                } else if matching.matches_with(&name, MatchOptions::new()) {
                    next.push(inside);
                }
            }
        }
        folders = next;
    }
    folders
}

/// Lists the folders in a folder. What cannot be read has none.
fn folders_in(root: &ProjectRoot, folder: &Path) -> Vec<String> {
    let Ok(path) = root.resolve(folder) else {
        return Vec::new();
    };
    // NOTE: our own design; Cargo reports a folder that cannot be read when it builds, and here
    // the packages in it are missing from the list.
    let Ok(entries) = path.absolute().read_dir() else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| {
            entry.path().is_dir() && !is_link_in_a_circle(&entry.path(), path.absolute())
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// Says whether a link leads to a folder that it stands in.
fn is_link_in_a_circle(entry: &Path, folder: &Path) -> bool {
    entry.is_symlink()
        && entry
            .canonicalize()
            .is_ok_and(|target| folder.starts_with(target))
}
