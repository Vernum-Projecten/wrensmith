// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_process::Word;

use crate::names::{Address, AddressProblem, BranchName, RemoteName};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// A server that the repository knows.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Remote {
    /// Its name here, such as `origin`.
    pub name: RemoteName,
    /// Where it is, or why the app does not go there.
    pub address: Result<Address, AddressProblem>,
}

impl Repository {
    /// Lists the servers.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when there is no answer.
    pub fn remotes(&self, watch: &Watch<'_>) -> Result<Vec<Remote>, GitError> {
        let names = self.server_names(watch)?;
        let remotes = names.into_iter().map(|name| {
            Ok(Remote {
                address: self.address_of(&name, watch)?,
                name,
            })
        });
        remotes.collect()
    }

    pub(crate) fn server_names(&self, watch: &Watch<'_>) -> Result<Vec<RemoteName>, GitError> {
        let names = self.ask(Order::look(&["remote"]), watch)?;
        let names = String::from_utf8_lossy(&names);
        Ok(names.lines().map(RemoteName::from_git).collect())
    }

    /// Returns the address that Git would use, after the settings that put another one in its place.
    ///
    /// <https://git-scm.com/docs/git-ls-remote#Documentation/git-ls-remote.txt---get-url>
    fn address_of(
        &self,
        name: &RemoteName,
        watch: &Watch<'_>,
    ) -> Result<Result<Address, AddressProblem>, GitError> {
        let order = Order::look(&["ls-remote", "--get-url"]);
        let order = order.word(Word::name(name.foreign())?);
        Ok(Address::from_git(&self.line(order, watch)?))
    }

    /// Makes sure that no address of a server starts a program, before anything is sent there or comes
    /// from there.
    pub(super) fn check_server(
        &self,
        name: &RemoteName,
        for_pushing: bool,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        self.address_of(name, watch)?.map_err(Problem::Address)?;
        if for_pushing {
            let order = Order::look(&["remote", "get-url", "--push", "--all"]);
            let done = self.run(order.word(Word::name(name.foreign())?), watch)?;
            // An address in the place of a name has no settings of its own, and was looked at above.
            if done.ended.went_well() {
                for address in String::from_utf8_lossy(&done.output).lines() {
                    Address::from_git(address).map_err(Problem::Address)?;
                }
            }
        }
        Ok(())
    }

    /// Returns what Git knows about the server of a branch.
    pub(super) fn tracked(
        &self,
        branch: &BranchName,
        watch: &Watch<'_>,
    ) -> Result<Tracked, GitError> {
        let order = Order::look(&[
            "for-each-ref",
            "--format=%(refname)%00%(upstream)%00%(upstream:remotename)%00\
             %(upstream:remoteref)%00%(push:remotename)%00%(push:remoteref)",
        ]);
        let answer = self.ask(
            order.word(Word::behind("refs/heads/", branch.foreign())),
            watch,
        )?;
        let answer = String::from_utf8_lossy(&answer);
        let own = format!("refs/heads/{}", branch.foreign().raw());
        let mut lines = answer.lines().map(|line| line.split('\0'));
        // The pattern also fits what lies in a folder of that name.
        let Some(mut fields) =
            lines.find_map(|mut fields| (fields.next() == Some(&own)).then_some(fields))
        else {
            // A branch without a commit has no upstream that Git tells.
            return Ok(Tracked::default());
        };
        let mut next = || fields.next().filter(|field| !field.is_empty());
        let (upstream, remote, there, push_remote, push_there) =
            (next(), next(), next(), next(), next());
        let branch = |name: Option<&str>| {
            name.and_then(|name| name.strip_prefix("refs/heads/"))
                .map(BranchName::from_git)
        };
        Ok(Tracked {
            upstream: upstream.map(ToOwned::to_owned),
            remote: remote.map(RemoteName::from_git),
            there: branch(there),
            push_remote: push_remote.map(RemoteName::from_git),
            push_there: branch(push_there),
        })
    }

    /// Returns the server for a branch that names none: `origin`, or the only one.
    pub(super) fn usual_server(&self, watch: &Watch<'_>) -> Result<RemoteName, GitError> {
        let mut names = self.server_names(watch)?;
        let origin = names.iter().position(|name| *name.foreign() == "origin");
        match (origin, names.len()) {
            (Some(place), _) => Ok(names.swap_remove(place)),
            (None, 1) => Ok(names.remove(0)),
            _ => Err(Problem::NoRemote.into()),
        }
    }
}

/// The branches on servers that a branch here belongs to.
#[derive(Debug, Default)]
pub(super) struct Tracked {
    /// The full name of the copy here, such as `refs/remotes/origin/main`.
    pub(super) upstream: Option<String>,
    /// Its server. `.` stands for this repository itself.
    pub(super) remote: Option<RemoteName>,
    /// Its name there.
    pub(super) there: Option<BranchName>,
    /// Where a push would go by the settings of the person.
    pub(super) push_remote: Option<RemoteName>,
    pub(super) push_there: Option<BranchName>,
}

/// Says whether a server is this repository itself, as for a branch that belongs to one beside it.
pub(super) fn is_here(server: &RemoteName) -> bool {
    *server.foreign() == "."
}
