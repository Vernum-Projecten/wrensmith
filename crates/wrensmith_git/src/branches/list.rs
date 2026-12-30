// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::Place;
use crate::names::{BranchName, CommitId};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{Apart, Upstream};

/// The branches of a repository, each list with the newest commit first.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Branches {
    /// The branches on this computer.
    pub here: Vec<Branch>,
    /// The branches on the servers, as they were at the last fetch. Their names begin with the name of the
    /// server.
    pub on_servers: Vec<Branch>,
    /// The branch that the others come together in, such as `main` or `origin/main`. Nothing means that
    /// nobody could tell, and then no branch counts as merged.
    pub main: Option<Place>,
}

/// One branch.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Branch {
    /// Its name. A slash in it can make folders.
    pub name: BranchName,
    /// Its last commit.
    pub last: CommitId,
    /// When that was made.
    pub when: Option<SystemTime>,
    /// Who wrote it.
    pub author: Foreign<String>,
    /// The address of that person, to know the own ones.
    pub author_address: Foreign<String>,
    /// The first line of its message.
    pub title: Foreign<String>,
    /// The branch on a server that it belongs to.
    pub upstream: Option<Upstream>,
    /// Whether [`Branches::main`] has all of its commits. A branch that a server squashed into one commit
    /// does not count, because Git cannot tell. Its [`Upstream::apart`] is often missing then.
    pub is_merged: bool,
    /// Whether it is the open one.
    pub is_open: bool,
    /// The folder where it is open, when that is another worktree of the repository.
    pub open_in: Option<Foreign<PathBuf>>,
}

/// The fields of one line, with a zero between them. No name and no title can hold a zero.
///
/// <https://git-scm.com/docs/git-for-each-ref#_field_names>
const FORMAT: &str = "--format=%(refname)%00%(objectname)%00%(committerdate:unix)%00%(authorname)%00\
                      %(authoremail:trim)%00%(contents:subject)%00%(upstream:short)%00\
                      %(upstream:track,nobracket)%00%(HEAD)%00%(worktreepath)%00%(symref)";

impl Repository {
    /// Lists the branches here and on the servers.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when there is no answer.
    pub fn branches(&self, watch: &Watch<'_>) -> Result<Branches, GitError> {
        let order = Order::look(&["for-each-ref", "--sort=-committerdate", FORMAT]);
        let order = order.fixed("refs/heads/").fixed("refs/remotes/");
        let answer = self.ask(order, watch)?;
        let Read {
            mut here,
            mut on_servers,
            heads,
        } = read(&String::from_utf8_lossy(&answer)).ok_or(Problem::StrangeAnswer)?;
        let main = find_main(&here, &on_servers, &heads);
        if let Some(main_place) = &main {
            let merged = self.merged_into(main_place, watch)?;
            for branch in &mut here {
                let place = Place::Branch(branch.name.clone());
                branch.is_merged = place != *main_place
                    && merged.contains(&format!("refs/heads/{}", branch.name.foreign().raw()));
            }
            for branch in &mut on_servers {
                let place = Place::OnServer(branch.name.clone());
                branch.is_merged = place != *main_place
                    && merged.contains(&format!("refs/remotes/{}", branch.name.foreign().raw()));
            }
        }
        Ok(Branches {
            here,
            on_servers,
            main,
        })
    }

    /// Returns the full names of all branches whose commits this one has.
    pub(super) fn merged_into(
        &self,
        main: &Place,
        watch: &Watch<'_>,
    ) -> Result<BTreeSet<String>, GitError> {
        let order = Order::look(&["for-each-ref", "--format=%(refname)", "--merged"]);
        let order = order.word(main.word());
        let order = order.fixed("refs/heads/").fixed("refs/remotes/");
        let names = self.ask(order, watch)?;
        let names = String::from_utf8_lossy(&names);
        Ok(names.lines().map(ToOwned::to_owned).collect())
    }

    /// Returns the branch with this name on this computer.
    pub(super) fn branch(&self, name: &BranchName, watch: &Watch<'_>) -> Result<Branch, GitError> {
        let order = Order::look(&["for-each-ref", FORMAT]);
        let order = order.word(Word::behind("refs/heads/", name.foreign()));
        let answer = self.ask(order, watch)?;
        let read = read(&String::from_utf8_lossy(&answer)).ok_or(Problem::StrangeAnswer)?;
        // The pattern also fits what lies in a folder of that name.
        let mut found = read.here.into_iter();
        let found = found.find(|branch| branch.name == *name);
        found.ok_or_else(|| Problem::NoSuchPlace.into())
    }
}

/// What the list of Git says.
#[derive(Debug, Default, Eq, PartialEq)]
struct Read {
    here: Vec<Branch>,
    on_servers: Vec<Branch>,
    /// The main branch of each server, from `origin/HEAD`.
    heads: Vec<BranchName>,
}

fn read(text: &str) -> Option<Read> {
    let mut all = Read::default();
    for line in text.lines() {
        let mut fields = line.split('\0');
        let mut next = || fields.next();
        let (name, last, when) = (next()?, next()?, next()?);
        let (author, address, title) = (next()?, next()?, next()?);
        let (upstream, apart, open, folder, leads_to) =
            (next()?, next()?, next()?, next()?, next()?);
        let is_open = open == "*";
        if let Some(leads_to) = leads_to.strip_prefix("refs/remotes/") {
            all.heads.push(BranchName::from_git(leads_to));
            continue;
        }
        let (name, side) = match name.strip_prefix("refs/heads/") {
            Some(name) => (name, &mut all.here),
            None => (name.strip_prefix("refs/remotes/")?, &mut all.on_servers),
        };
        let when = when.parse().ok().map(Duration::from_secs);
        side.push(Branch {
            name: BranchName::from_git(name),
            last: CommitId::read(last)?,
            when: when.and_then(|when| SystemTime::UNIX_EPOCH.checked_add(when)),
            author: author.into(),
            author_address: address.into(),
            title: title.into(),
            upstream: (!upstream.is_empty()).then(|| Upstream {
                name: upstream.into(),
                apart: read_apart(apart),
            }),
            is_merged: false,
            is_open,
            open_in: (!folder.is_empty() && !is_open).then(|| PathBuf::from(folder).into()),
        });
    }
    Some(all)
}

/// Reads `ahead 2, behind 1`. It is empty when the two are the same, and `gone` when one is missing.
fn read_apart(text: &str) -> Option<Apart> {
    let mut apart = Apart::default();
    for part in text.split(", ").filter(|part| !part.is_empty()) {
        match part.split_once(' ')? {
            ("ahead", count) => apart.ahead = count.parse().ok()?,
            ("behind", count) => apart.behind = count.parse().ok()?,
            _ => return None,
        }
    }
    Some(apart)
}

/// Finds the main branch: what the server says, with `origin` first, and then the usual names.
///
/// The server knows more merged branches than an old copy on this computer.
fn find_main(here: &[Branch], on_servers: &[Branch], heads: &[BranchName]) -> Option<Place> {
    let is_origin = |name: &&BranchName| name.foreign().raw().starts_with("origin/");
    let told = heads.iter().find(is_origin).or_else(|| heads.first());
    let has =
        |branches: &[Branch], name: &BranchName| branches.iter().any(|branch| branch.name == *name);
    if let Some(told) = told.filter(|told| has(on_servers, told)) {
        return Some(Place::OnServer(told.clone()));
    }
    let usual = ["main", "master"].map(BranchName::from_git);
    for name in &usual {
        let on_server = BranchName::from_git(&format!("origin/{}", name.foreign().raw()));
        if has(on_servers, &on_server) {
            return Some(Place::OnServer(on_server));
        }
    }
    let found = usual.into_iter().find(|name| has(here, name));
    found.map(Place::Branch)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789012345678901234567890123456789";

    fn line(name: &str, upstream: &str, apart: &str, open: &str, leads_to: &str) -> String {
        format!(
            "{name}\0{ID}\x001700000000\0Ann\0ann@example.org\0A title\0{upstream}\0{apart}\0{open}\0\0{leads_to}\n"
        )
    }

    #[test]
    fn a_list_of_branches_is_read() {
        let text = [
            line(
                "refs/heads/feature/a",
                "origin/feature/a",
                "ahead 2, behind 1",
                "*",
                "",
            ),
            line("refs/heads/old", "origin/old", "gone", " ", ""),
            line("refs/heads/same", "origin/same", "", " ", ""),
            line("refs/heads/alone", "", "", " ", ""),
            line(
                "refs/remotes/origin/HEAD",
                "",
                "",
                " ",
                "refs/remotes/origin/trunk",
            ),
            line("refs/remotes/origin/trunk", "", "", " ", ""),
        ]
        .concat();
        let read = read(&text).expect("a list");
        let apart: Vec<_> = read
            .here
            .iter()
            .map(|branch| branch.upstream.as_ref().map(|upstream| upstream.apart))
            .collect();
        let far = Apart {
            ahead: 2,
            behind: 1,
        };
        let expected = [
            Some(Some(far)),
            Some(None),
            Some(Some(Apart::default())),
            None,
        ];
        assert_eq!(apart, expected);
        assert!(read.here[0].is_open && !read.here[1].is_open);
        assert_eq!(read.on_servers.len(), 1);
        let main = find_main(&read.here, &read.on_servers, &read.heads);
        assert_eq!(
            main,
            Some(Place::OnServer(BranchName::from_git("origin/trunk")))
        );
        assert_eq!(super::read("rubbish\n"), None);
    }
}
