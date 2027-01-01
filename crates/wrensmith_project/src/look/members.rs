// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use glob::{MatchOptions, Pattern};

use super::budget::Budget;
use super::manifest::{Manifest, Source};
use super::read::{self, FileProblem, FileProblemKind, WRITTEN};
use wrensmith_place::{ProjectRoot, leads_to_another_computer};

pub(super) const MANIFEST: &str = "Cargo.toml";

/// More packages than this are not looked at, so a strange project does not fill the memory.
const MOST: usize = 2_000;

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
    /// Folders outside the project that it uses, as it names them.
    pub(super) outside: Vec<PathBuf>,
    pub(super) problems: Vec<FileProblem>,
    /// The first file that could not be used and that Cargo would read.
    pub(super) unread: Option<FileProblem>,
}

/// Finds the packages of a workspace and every local package that they use.
pub(super) fn find(root: &ProjectRoot, workspace: &Manifest, budget: &Budget<'_>) -> Members {
    let mut found = Members::default();
    let listed = workspace.workspace_list("members");
    let named = folders_of(&listed);
    let excluded = folders_of(&workspace.workspace_list("exclude"));
    let is_excluded =
        |folder: &Path| starts_with_one(folder, &excluded) && !starts_with_one(folder, &named);
    let mut waiting: VecDeque<(PathBuf, Reason)> = VecDeque::new();
    if workspace.name().is_some() {
        waiting.push_back((PathBuf::new(), Reason::Opened));
    }
    for pattern in listed.iter().collect::<BTreeSet<_>>() {
        if !budget.step() {
            break;
        }
        match read::inside(Path::new(""), Path::new(pattern)) {
            Some(path) => {
                let folders = expand(root, &path, budget);
                waiting.extend(folders.into_iter().map(|folder| (folder, Reason::Listed)));
            }
            // Cargo builds it all the same, and nothing out there was looked at.
            None => found.outside.push(pattern.into()),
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
            budget.leave_out();
        }
        if !budget.step() {
            break;
        }
        let file = folder.join(MANIFEST);
        let manifest = match read::toml(root, &file, WRITTEN) {
            Ok(Some(document)) => Manifest::new(document),
            // A pattern also finds folders that hold no package, and Cargo passes over those.
            Ok(None) if reason == Reason::Listed && !named.contains(&folder) => continue,
            Ok(None) => {
                found.problems.push(FileProblem {
                    file: file.into(),
                    kind: FileProblemKind::Missing,
                });
                continue;
            }
            Err(kind) => {
                let problem = FileProblem {
                    file: file.into(),
                    kind,
                };
                // What leads out of the project was no file to read, and Cargo builds nothing of an excluded folder.
                let counts = problem.kind != FileProblemKind::Outside
                    && (reason == Reason::Used || !is_excluded(&folder));
                if counts {
                    found.unread.get_or_insert_with(|| problem.clone());
                }
                found.problems.push(problem);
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
        let belongs =
            reason == Reason::Opened || (workspace.is_workspace() && !is_excluded(&folder));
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

fn folders_of(list: &[String]) -> BTreeSet<PathBuf> {
    let folders = list.iter();
    folders
        .filter_map(|one| read::inside(Path::new(""), Path::new(one)))
        .collect()
}

fn starts_with_one(folder: &Path, list: &BTreeSet<PathBuf>) -> bool {
    folder.ancestors().any(|above| list.contains(above))
}

/// Returns the folders that a pattern such as `crates/*` stands for.
///
/// Links are followed by [`ProjectRoot::resolve`] later, which refuses those that lead out.
fn expand(root: &ProjectRoot, path: &Path, budget: &Budget<'_>) -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::new()];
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
            if !budget.step() {
                return next;
            }
            for name in folders_in(root, &folder, budget) {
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
fn folders_in(root: &ProjectRoot, folder: &Path, budget: &Budget<'_>) -> Vec<String> {
    let Ok(path) = root.resolve(folder) else {
        return Vec::new();
    };
    // NOTE: our own design; Cargo reports a folder that cannot be read when it builds, and here
    // the packages in it are missing from the list.
    let Ok(entries) = path.absolute().read_dir() else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .take_while(|_| budget.step())
        .flatten()
        .filter(|entry| {
            read::is_folder(root, entry)
                && !is_link_in_a_circle(root, &entry.path(), path.absolute())
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// Says whether a link leads to a folder that it stands in.
fn is_link_in_a_circle(root: &ProjectRoot, entry: &Path, folder: &Path) -> bool {
    entry.is_symlink()
        && !leads_to_another_computer(root.folder(), entry)
        && entry
            .canonicalize()
            .is_ok_and(|target| folder.starts_with(target))
}
