// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::{Path, PathBuf};

use wrensmith_project::Foreign;

/// The place of a file in a repository, seen from its first folder.
///
/// On macOS and Linux it is exact. Windows can hold no name that is not Unicode, so there such a name
/// loses a part, and Git then says that it does not know the file.
#[derive(Clone, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RepoPath(Foreign<PathBuf>);

impl RepoPath {
    pub(crate) fn from_git(bytes: &[u8]) -> Self {
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStrExt as _;
            PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
        };
        #[cfg(not(unix))]
        let path = PathBuf::from(String::from_utf8_lossy(bytes).into_owned());
        Self(path.into())
    }

    /// Returns it for the screen, and exactly with [`Foreign::raw`].
    #[must_use]
    pub const fn foreign(&self) -> &Foreign<PathBuf> {
        &self.0
    }

    /// Says whether a part of the path is the folder of a repository.
    pub(crate) fn is_inside_git(&self) -> bool {
        let mut parts = self.0.raw().iter();
        parts.any(|part| part.eq_ignore_ascii_case(".git"))
    }

    /// Returns where the file lies when this is the first folder of the repository.
    ///
    /// Nothing comes back for a name that leads out of it, which Git itself never writes.
    pub(crate) fn below(&self, top: &Path) -> Option<PathBuf> {
        let path = self.0.raw();
        let is_plain = path
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
        (is_plain && !path.as_os_str().is_empty()).then(|| top.join(path))
    }

    /// Returns it in the form of Git.
    pub(crate) fn to_git(&self) -> Vec<u8> {
        self.0.raw().as_os_str().as_encoded_bytes().to_vec()
    }
}

impl fmt::Display for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Debug for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Writes a list for `--pathspec-from-file`. Each name stands for itself, also `:(glob)*`.
pub(crate) fn as_pathspecs<'a>(paths: impl IntoIterator<Item = &'a RepoPath>) -> Vec<u8> {
    let mut list = Vec::new();
    for path in paths {
        list.extend_from_slice(PATHSPEC.as_bytes());
        list.extend(path.to_git());
        list.push(0);
    }
    list
}

/// Makes the name behind it mean exactly one path from the first folder.
///
/// <https://git-scm.com/docs/gitglossary#Documentation/gitglossary.txt-pathspec>
pub(crate) const PATHSPEC: &str = ":(top,literal)";
