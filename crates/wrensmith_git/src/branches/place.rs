// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use crate::names::{BranchName, CommitId};

/// A point in the history.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Place {
    /// What is open now.
    Here,
    /// The last commit of a branch on this computer.
    Branch(BranchName),
    /// The last commit of a branch on a server, such as `origin/main`, as it was at the last fetch.
    OnServer(BranchName),
    /// A tag.
    Tag(Foreign<String>),
    /// One commit.
    Commit(CommitId),
}

impl Place {
    /// Returns the full name, which no branch or tag with another name can stand for.
    ///
    /// <https://git-scm.com/docs/gitrevisions#Documentation/gitrevisions.txt-emltrefnamegtem>
    pub(crate) fn word(&self) -> Word {
        match self {
            Self::Here => Word::fixed("HEAD"),
            Self::Branch(name) => Word::behind("refs/heads/", name.foreign()),
            Self::OnServer(name) => Word::behind("refs/remotes/", name.foreign()),
            Self::Tag(name) => Word::behind("refs/tags/", name),
            Self::Commit(commit) => commit.word(),
        }
    }

    /// The same, for the commit behind it. A tag can be more than a name.
    pub(crate) fn commit_word(&self) -> Word {
        let whole = |name: &str| Foreign::from(format!("{name}^{{commit}}"));
        match self {
            Self::Here => Word::fixed("HEAD^{commit}"),
            Self::Branch(name) => Word::behind("refs/heads/", &whole(name.foreign().raw())),
            Self::OnServer(name) => Word::behind("refs/remotes/", &whole(name.foreign().raw())),
            Self::Tag(name) => Word::behind("refs/tags/", &whole(name.raw())),
            Self::Commit(commit) => commit.word(),
        }
    }
}
