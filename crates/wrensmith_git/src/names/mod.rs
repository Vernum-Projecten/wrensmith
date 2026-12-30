// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Names that come from a repository or from the person, none of which can become an option of Git.
//!
//! - `path`: a file in a repository
//! - `branch`: a branch, a remote and a commit
//! - `address`: where a project comes from

mod address;
mod branch;
mod path;

pub use address::{Address, AddressKind, AddressProblem};
pub use branch::{BranchName, CommitId, NameProblem, RemoteName};
pub use path::RepoPath;
pub(crate) use path::{PATHSPEC, as_pathspecs};
