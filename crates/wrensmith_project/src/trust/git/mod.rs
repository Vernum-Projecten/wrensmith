// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What Git would start in a project, read without starting Git.
//!
//! - `ignored`: finds the rules for files that Git ignores
//! - `owner`: says why Git itself would not work in a repository
//! - `place`: tells whether Git takes a folder for a repository, and which parts it has
//! - `reader`: finds every settings file and hook of a repository, with its submodules
//! - `kind`: says what a setting does

mod ignored;
mod kind;
mod owner;
mod place;
mod reader;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub use ignored::IgnoreRules;
pub use owner::{GitRefuses, Owner, Stranger};
pub(super) use owner::{User, refuses_new};
pub use place::{GitPlace, GitTree};
pub use reader::both_sides;

use owner::{Found, refuses};
use reader::Reader;

use super::origin::Origin;
use super::programs::{ProgramSetting, SettingKind};
use super::question::OwnFolders;
use crate::look::budget::Budget;
use wrensmith_place::ProjectRoot;

/// What the files of a Git repository say.
#[derive(Debug)]
pub(super) struct Repository {
    pub(super) origin: Origin,
    /// Where Git finds it, or nothing when there is none.
    pub(super) place: Option<GitPlace>,
    /// The folder with its `.git`, or nothing for one that looks like the inside of `.git`.
    top: Option<PathBuf>,
    /// Why Git finds it and does not work in it.
    pub(super) refuses: Option<GitRefuses>,
    /// Settings and hooks that start a program when a Git command runs, and what we cannot read.
    pub(super) programs: Vec<ProgramSetting>,
    /// Files outside the repository that its settings include, and the hooks in a folder there. They are not
    /// shown, because nobody asked us to look there.
    pub(super) outside: Vec<(PathBuf, Vec<u8>)>,
}

impl Repository {
    /// Says whether every file could be read, so that a change in one would show.
    pub(super) fn is_known(&self) -> bool {
        let mut kinds = self.programs.iter().map(|setting| setting.kind);
        kinds.all(|kind| kind != SettingKind::Unreadable)
    }
}

/// Looks for the repository that a folder belongs to, as Git does: there, and then higher up.
///
/// What looks like a repository and is none for Git is read too, because it can become one.
///
/// `asked` is the folder where Git would run, in the project.
pub(super) fn look(
    root: &ProjectRoot,
    asked: &Path,
    own: &OwnFolders,
    budget: &Budget<'_>,
) -> Repository {
    let mut found = Repository {
        origin: Origin::NoRepository,
        place: None,
        top: None,
        refuses: None,
        programs: Vec::new(),
        outside: Vec::new(),
    };
    for folder in root.folder().ancestors() {
        let git = folder.join(".git");
        // Git also takes a folder that looks like the inside of `.git`.
        let has = |name: &str| folder.join(name).symlink_metadata().is_ok();
        let has_git = has(".git");
        let is_inside = has("HEAD") && (has("commondir") || has("objects") && has("refs"));
        let mut goes_on = true;
        for (is_there, is_bare) in [(has_git, false), (is_inside, true)] {
            if !is_there || !goes_on {
                continue;
            }
            let mut reader = Reader::new(root, folder, asked, own, budget);
            let read = if is_bare {
                reader.inside_of_git(folder, None)
            } else {
                reader.repository(&git)
            };
            goes_on = read.git_goes_on;
            if found.origin == Origin::NoRepository || !goes_on {
                found.origin = read.origin;
            }
            found.refuses = read.place.as_ref().and_then(|place| {
                // Git asks about the real folder that the file `.git` leads to, and never about a link.
                let named = place.folder().canonicalize();
                let named = named.as_deref().unwrap_or(place.folder());
                let parts = Found {
                    file: Some(&*git).filter(|git| !is_bare && !git.is_dir()),
                    tree: (!is_bare).then_some(folder),
                    folder: match is_bare {
                        true => folder,
                        false if git.is_dir() => &git,
                        false => named,
                    },
                };
                refuses(&parts, asked, own)
            });
            found.top = (read.place.is_some() && !is_bare).then(|| folder.to_owned());
            found.place = read.place;
            let (programs, outside) = reader.finish();
            found.programs.extend(programs);
            found.outside.extend(outside);
        }
        if !goes_on {
            break;
        }
    }
    // Two repositories can lead to the same hook.
    let mut seen = BTreeSet::new();
    found
        .programs
        .retain(|setting| seen.insert(setting.clone()));
    found
}

/// Says whether something between a folder and the project above it could be another repository.
///
/// Git takes the nearest one, and the user saw the one of the project.
pub(super) fn lies_between(root: &ProjectRoot, folder: &Path) -> bool {
    folder
        .ancestors()
        .take_while(|folder| *folder != root.folder())
        .flat_map(|folder| [folder.join(".git"), folder.join("HEAD")])
        .any(|part| part.symlink_metadata().is_ok())
}
