// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use super::look;
use super::owner::{expanded, values};
use crate::look::budget::{Budget, TIME};
use crate::trust::question::OwnFolders;
use wrensmith_place::ProjectRoot;

/// Where the rules stand that say which files of a project Git ignores.
///
/// <https://git-scm.com/docs/gitignore>
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IgnoreRules {
    /// The first folder of the repository, or the one of the project when it lies in none. Every
    /// `.gitignore` from here down counts. It has the form of [`ProjectRoot::folder`], so one starts
    /// with the other.
    pub top: PathBuf,
    /// Files with rules for the whole repository, and the later ones count more. They can be missing,
    /// and every `.gitignore` counts more than they do.
    pub files: Vec<PathBuf>,
}

impl OwnFolders {
    /// Finds the rules for a project. It starts no Git, so it also works in a folder that nobody
    /// trusts, and without Git on the computer.
    #[must_use]
    pub fn ignore_rules(&self, root: &ProjectRoot) -> IgnoreRules {
        let mut files = Vec::new();
        let named = values(self, "core", "excludesfile").and_then(|mut values| values.pop());
        files.extend(match named {
            Some(value) => expanded(&value, self).map(PathBuf::from),
            None => self
                .home
                .as_ref()
                .map(|home| home.join(".config/git/ignore")),
        });
        let budget = Budget::new(TIME, &|| true);
        let found = look(root, root.folder(), self, &budget);
        files.extend(found.place.map(|place| place.common().join("info/exclude")));
        IgnoreRules {
            top: found.top.unwrap_or_else(|| root.folder().to_owned()),
            files,
        }
    }
}
