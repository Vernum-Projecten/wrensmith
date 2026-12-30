// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use wrensmith_process::{UserChoice, Word};
use wrensmith_project::move_folder;

use crate::names::{Address, BranchName};
use crate::problem::{GitError, Problem};
use crate::program::GitProgram;
use crate::run::{Order, Watch};

/// What there is at an address.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct AtAddress {
    /// The branches, in the order of their names. A new project has none.
    pub branches: Vec<BranchName>,
    /// The branch that opens by itself.
    pub main: Option<BranchName>,
}

/// A copy of a project that somebody wants.
#[derive(Clone, Debug)]
pub struct NewCopy {
    /// Where it is.
    pub address: Address,
    /// The new folder, as a full path. It may be there when it is empty.
    pub folder: PathBuf,
    /// The branch to open, or nothing for the one that opens by itself.
    pub branch: Option<BranchName>,
    /// How many commits of each branch to get, or nothing for all of them.
    pub newest: Option<NonZeroU32>,
}

impl GitProgram {
    /// Says whether Git can reach a project, and which branches it has. It copies nothing.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NotThere`], [`Problem::SignIn`], [`Problem::Unreachable`] or another problem.
    pub fn look_at(&self, address: &Address, watch: &Watch<'_>) -> Result<AtAddress, GitError> {
        let order = Order::work(&["ls-remote", "--symref", "--"]);
        let order = order
            .word(typed(address))
            .fixed("HEAD")
            .fixed("refs/heads/*");
        let answer = self.runner().run_nowhere(order, watch)?.well()?;
        Ok(read(&String::from_utf8_lossy(&answer)))
    }

    /// Copies a project to this computer, and returns its folder.
    ///
    /// There is the whole project afterwards, or nothing. The folder is a stranger: nothing of it ran, and
    /// nobody trusts it. Open it as any other one, with `look_at` and `TrustQuestion` of
    /// `wrensmith_project`.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::FolderTaken`] when there is something in the folder, and the problems of
    /// [`GitProgram::look_at`].
    pub fn copy(&self, new: &NewCopy, watch: &Watch<'_>) -> Result<PathBuf, GitError> {
        let taken = || Problem::FolderTaken(new.folder.clone());
        if !new.folder.is_absolute() || !is_free(&new.folder)? {
            return Err(taken().into());
        }
        let (Some(around), Some(name)) = (new.folder.parent(), new.folder.file_name()) else {
            return Err(taken().into());
        };
        fs::create_dir_all(around)?;
        // It comes into a hidden folder beside its place first, so nobody sees half of a project.
        let hidden = tempfile::Builder::new()
            .prefix(".wrensmith-copy-")
            .tempdir_in(around)?;
        let inside = hidden.path().join(name);
        let mut order = Order::work(&["clone", "--progress", "--no-recurse-submodules"]);
        if let Some(newest) = new.newest {
            let newest = Word::number(newest.get().into());
            order = order
                .word(Word::joined("--depth=", &newest))
                .fixed("--no-single-branch");
        }
        if let Some(branch) = &new.branch {
            order = order.word(Word::behind("--branch=", branch.foreign()));
        }
        let order = order
            .fixed("--")
            .word(typed(&new.address))
            .word(Word::path(&inside)?);
        self.runner().run_nowhere(order, watch)?.well()?;
        match move_folder(&inside, &new.folder) {
            Ok(()) => Ok(new.folder.clone()),
            Err(_) if !is_free(&new.folder)? => Err(taken().into()),
            Err(error) => Err(error.into()),
        }
    }
}

/// The person typed the address. It holds no password, and no program starts for it.
fn typed(address: &Address) -> Word {
    Word::chosen(UserChoice::made_by_the_user(address.whole()))
}

/// Says whether there is nothing in a place, or an empty folder.
fn is_free(folder: &Path) -> io::Result<bool> {
    match folder.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
        Ok(found) if found.is_dir() => Ok(folder.read_dir()?.next().is_none()),
        Ok(_) => Ok(false),
    }
}

/// Reads lines such as `ref: refs/heads/main\tHEAD` and `<commit>\trefs/heads/main`.
///
/// <https://git-scm.com/docs/git-ls-remote#_output>
fn read(answer: &str) -> AtAddress {
    let (mut branches, mut main) = (Vec::new(), None);
    for (what, name) in answer.lines().filter_map(|line| line.split_once('\t')) {
        let branch = |name: &str| name.strip_prefix("refs/heads/").map(BranchName::from_git);
        if let (Some(leads_to), "HEAD") = (what.strip_prefix("ref: "), name) {
            main = branch(leads_to);
        } else {
            branches.extend(branch(name));
        }
    }
    AtAddress { branches, main }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_of_a_server_is_read() {
        let id = "0123456789012345678901234567890123456789";
        let answer = format!(
            "ref: refs/heads/trunk\tHEAD\n{id}\tHEAD\n{id}\trefs/heads/a/b\n{id}\trefs/heads/trunk\n"
        );
        let names = ["a/b", "trunk"].map(BranchName::from_git);
        let expected = AtAddress {
            main: Some(BranchName::from_git("trunk")),
            branches: names.to_vec(),
        };
        assert_eq!(read(&answer), expected);
        let nothing = AtAddress {
            main: None,
            branches: Vec::new(),
        };
        assert_eq!(read(""), nothing);
    }
}
