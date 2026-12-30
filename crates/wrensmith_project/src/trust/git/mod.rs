// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What Git would start in a project, read without starting Git.
//!
//! - `reader`: finds every settings file and hook of a repository, with its submodules
//! - `kind`: says what a setting does

mod kind;
mod reader;

use std::path::PathBuf;

use reader::Reader;

use super::origin::Origin;
use super::programs::{ProgramSetting, SettingKind};
use super::question::OwnFolders;
use crate::look::budget::Budget;
use crate::path::ProjectRoot;

/// What the files of a Git repository say.
#[derive(Debug)]
pub(super) struct Repository {
    pub(super) origin: Origin,
    /// Settings and hooks that start a program when a Git command runs, and what we cannot read.
    pub(super) programs: Vec<ProgramSetting>,
    /// Files outside the repository that its settings include, with their whole text. They are not
    /// shown, because nobody asked us to look there.
    pub(super) outside: Vec<(PathBuf, String)>,
}

impl Repository {
    /// Says whether every file could be read, so that a change in one would show.
    pub(super) fn is_known(&self) -> bool {
        let mut kinds = self.programs.iter().map(|setting| setting.kind);
        kinds.all(|kind| kind != SettingKind::Unreadable)
    }
}

/// Looks for the repository that a folder belongs to, as Git does: there, and then higher up.
pub(super) fn look(root: &ProjectRoot, own: &OwnFolders, budget: &Budget<'_>) -> Repository {
    for folder in root.folder().ancestors() {
        let mut reader = Reader::new(root, folder, own, budget);
        let git = folder.join(".git");
        if git.symlink_metadata().is_ok() {
            let origin = reader.repository(&git);
            return reader.finish(origin);
        }
        // Git also takes a folder that looks like the inside of `.git`.
        if folder == root.folder()
            && ["HEAD", "objects", "refs"]
                .iter()
                .all(|name| folder.join(name).symlink_metadata().is_ok())
        {
            let origin = reader.inside_of_git(folder, None);
            return reader.finish(origin);
        }
        if own
            .home
            .as_deref()
            .is_some_and(|home| Some(home) == folder.parent())
        {
            break;
        }
    }
    Repository {
        origin: Origin::NoRepository,
        programs: Vec::new(),
        outside: Vec::new(),
    }
}
