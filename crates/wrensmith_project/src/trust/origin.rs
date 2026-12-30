// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::Foreign;

/// Where a project came from, as far as its files say. A project can lie about it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Origin {
    /// It lies in a Git repository with these other places. The list can be empty.
    Git(Vec<Remote>),
    /// It lies in no Git repository.
    NoRepository,
    /// There is a Git repository, and its settings cannot be read or stand somewhere else.
    Unknown,
}

/// Another place of a Git repository, such as `origin`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Remote {
    /// Its name in Git.
    pub name: Foreign<String>,
    /// Its address without a user name, a password or a key, such as `github.com/ann/game`.
    pub address: Foreign<String>,
}

/// Takes everything out of an address that can be secret, and what only a program needs.
///
/// Git knows three forms: a URL, `user@host:path` and a folder.
/// <https://git-scm.com/docs/git-clone#_git_urls>
pub(super) fn shown(address: &str) -> String {
    let without_extra = |text: &str| {
        let end = text.find(['?', '#']).unwrap_or(text.len());
        text.get(..end).unwrap_or(text).to_owned()
    };
    let host = |text: &str| {
        text.rsplit_once('@')
            .map_or(text, |(_, host)| host)
            .to_owned()
    };
    if let Some((scheme, rest)) = address.split_once("://") {
        let rest = without_extra(rest);
        if scheme.eq_ignore_ascii_case("file") {
            return rest;
        }
        let (server, path) = rest.split_once('/').unwrap_or((&rest, ""));
        let path = path.trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        return if path.is_empty() {
            host(server)
        } else {
            format!("{}/{path}", host(server))
        };
    }
    // A colon before the first slash makes it an address, and one letter before it a drive.
    if let Some((server, path)) = address.split_once(':')
        && !server.contains('/')
        && !server.contains('\\')
        && server.len() > 1
    {
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        return format!("{}/{path}", host(server));
    }
    address.to_owned()
}
