// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::names::{CommitId, RepoPath};

/// A file that differs from the last commit.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct ChangedFile {
    /// Where it is, or was when it is gone.
    pub path: RepoPath,
    /// What happened to it.
    pub change: Change,
    /// Whether the index of Git has a part in it.
    pub index: InIndex,
    /// What it is now, or was when it is gone.
    pub kind: FileKind,
    /// Its content in the last commit.
    pub(crate) before: Option<CommitId>,
}

/// What happened to a file since the last commit.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Change {
    /// It is new, and possibly unknown to Git until now.
    New,
    /// It has another content or other rights.
    Changed,
    /// It became something else, such as a link.
    AnotherKind,
    /// It is gone.
    Deleted,
    /// It got another place, and possibly another content too.
    Moved {
        /// Where it was.
        from: RepoPath,
    },
    /// Two sides changed it, and nobody chose yet.
    Conflict(Conflict),
    /// Git shall not have it any more, and the file is still there. That is `git rm --cached`.
    TakenOut,
    /// It is new in the index only. The file itself is gone.
    OnlyInIndex,
}

/// What the two sides did to a file. "Ours" is the open branch in a merge, and the other one in a
/// rebase.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Conflict {
    /// Both deleted it. It happens when both gave it another name.
    BothDeleted,
    /// Only we added it.
    AddedByUs,
    /// They deleted it, and we changed it.
    DeletedByThem,
    /// Only they added it.
    AddedByThem,
    /// We deleted it, and they changed it.
    DeletedByUs,
    /// Both added it with another content.
    BothAdded,
    /// Both changed it.
    BothChanged,
}

/// What the index of Git has of a changed file. Another program or `git add` puts something there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InIndex {
    /// Nothing new.
    Nothing,
    /// The same as the file.
    Same,
    /// Another version than both the file and the last commit. It exists nowhere else.
    Another,
}

impl ChangedFile {
    /// Says whether Git knows the file. A new one that is in the index counts, and any other new one not.
    pub(crate) fn is_known(&self) -> bool {
        self.change != Change::New || self.index != InIndex::Nothing
    }
}

/// What stands at a path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileKind {
    /// An ordinary file.
    File,
    /// A file that can be started, on macOS and Linux.
    Program,
    /// A symbolic link.
    Link,
    /// Another repository, as a submodule.
    Repository,
}

impl FileKind {
    /// Reads the number of Git. Nothing comes back when there is nothing.
    ///
    /// <https://git-scm.com/docs/git-fast-import#_filemodify>
    pub(crate) fn read(mode: &str) -> Option<Self> {
        match mode {
            "100755" => Some(Self::Program),
            "120000" => Some(Self::Link),
            "160000" => Some(Self::Repository),
            _ if mode.starts_with("100") => Some(Self::File),
            _ => None,
        }
    }

    /// Returns the number of Git.
    pub(crate) const fn mode(self) -> &'static str {
        match self {
            Self::File => "100644",
            Self::Program => "100755",
            Self::Link => "120000",
            Self::Repository => "160000",
        }
    }
}
