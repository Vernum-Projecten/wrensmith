// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use gix_config::File;

/// The folders of a repository, as Git finds them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitPlace {
    pub(super) folder: PathBuf,
    pub(super) common: PathBuf,
    pub(super) tree: GitTree,
}

/// The working folder of a repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GitTree {
    /// Git finds this one.
    At(PathBuf),
    /// The settings of the repository name one, or say that there is none. Git reads them by itself.
    InItsSettings,
    /// The folder looks like the inside of `.git`, so there is none.
    None,
}

impl GitPlace {
    /// Returns the folder that Git calls `GIT_DIR`.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Returns the folder that holds the settings and hooks. It is another one in a worktree.
    #[must_use]
    pub fn common(&self) -> &Path {
        &self.common
    }

    /// Returns the working folder.
    #[must_use]
    pub const fn tree(&self) -> &GitTree {
        &self.tree
    }
}

/// Says whether Git takes this text of `HEAD`: the name of a branch, or a commit.
///
/// <https://git-scm.com/docs/gitrepository-layout#Documentation/gitrepository-layout.txt-HEAD>
pub(super) fn is_head(text: &str) -> bool {
    const SHORTEST_COMMIT: usize = 40;
    // Git reads no more of it.
    let text = text.get(..255).unwrap_or(text);
    text.strip_prefix("ref:").map_or_else(
        || {
            let digits = text.bytes().take_while(u8::is_ascii_hexdigit);
            digits.count() >= SHORTEST_COMMIT
        },
        |name| {
            let name = name.trim_start_matches([' ', '\t', '\n', '\r']);
            name.starts_with("refs/")
        },
    )
}

/// Returns the last value of a setting that has no name in quotes. That one counts for Git.
pub(super) fn last(file: &File, section: &str, key: &str) -> Option<String> {
    file.sections()
        .filter(|part| {
            let header = part.header();
            header.subsection_name().is_none()
                && header.name().to_string().eq_ignore_ascii_case(section)
        })
        .flat_map(|part| part.body())
        .filter(|(name, _)| name.eq_ignore_ascii_case(key))
        .last()
        .map(|(_, value)| value.to_string())
}

/// Reads a switch. A value that Git would refuse counts as on.
pub(super) fn is_on(value: Option<String>) -> bool {
    value.is_some_and(|value| {
        !matches!(
            value.to_ascii_lowercase().as_str(),
            "" | "false" | "no" | "off" | "0"
        )
    })
}
