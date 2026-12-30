// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::Path;

use wrensmith_project::Foreign;

/// Where a project comes from, such as `https://github.com/noor/island.git`.
///
/// Its texts for the screen and for a log have no name and no password in it.
#[derive(Clone, Eq, PartialEq)]
pub struct Address {
    whole: String,
    kind: AddressKind,
    shown: Foreign<String>,
    holds_a_secret: bool,
}

/// How Git gets to an address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum AddressKind {
    /// `https://`, with the sign-in of a credential helper.
    Https,
    /// `http://`. Everybody on the way can read and change it, so say that.
    Http,
    /// `ssh://` or `git@server:path`, with an SSH key.
    Ssh,
    /// `git://`, which has no sign-in. Everybody on the way can read and change it.
    Git,
    /// A folder on this computer or a share.
    Folder,
}

/// Why Git does not get this address from us.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum AddressProblem {
    /// There is no text.
    #[error("there is no address")]
    Empty,
    /// It holds a password or a key. Git would write it into the settings of the project.
    #[error("the address holds a password or a key")]
    HoldsASecret,
    /// Git would start a program for it, as with `ext::`.
    #[error("the address names a program")]
    NamesAProgram,
    /// This is no kind of address that Git takes, or a path that does not start at the root.
    #[error("this is no address of a Git project")]
    Unknown,
    /// It has a sign that cannot stand in an address, or its server begins with `-`.
    #[error("the address has a sign that cannot stand there")]
    OddSign,
}

/// The starts of tokens that GitHub and GitLab give out. People paste them as a name.
///
/// <https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/about-authentication-to-github#githubs-token-formats>
/// and <https://docs.gitlab.com/security/tokens/#token-prefixes>
const TOKENS: [&str; 7] = [
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
];

/// No name for a sign-in is this long. A token is.
const LONGEST_NAME: usize = 39;

impl Address {
    /// Reads what a person typed or pasted.
    ///
    /// # Errors
    ///
    /// Returns an [`AddressProblem`] for something that Git should not get.
    pub fn typed(text: &str) -> Result<Self, AddressProblem> {
        let mut text = text.trim();
        if text.is_empty() {
            return Err(AddressProblem::Empty);
        }
        if text.starts_with("https://") || text.starts_with("http://") {
            // A browser adds what no server for Git needs, and a token can stand there.
            text = text.split(['?', '#']).next().unwrap_or(text);
        }
        let address = Self::from_git(text)?;
        if address.holds_a_secret {
            return Err(AddressProblem::HoldsASecret);
        }
        if address.kind == AddressKind::Folder
            && !address.whole.starts_with("file://")
            && !Path::new(&address.whole).is_absolute()
        {
            return Err(AddressProblem::Unknown);
        }
        Ok(address)
    }

    /// Reads an address from the settings of a repository. It can hold a password that somebody put there.
    pub(crate) fn from_git(text: &str) -> Result<Self, AddressProblem> {
        if text.is_empty() {
            return Err(AddressProblem::Empty);
        }
        if text.starts_with('-') || text.chars().any(char::is_control) {
            return Err(AddressProblem::OddSign);
        }
        if names_a_program(text) {
            return Err(AddressProblem::NamesAProgram);
        }
        let (kind, rest) = if let Some((scheme, rest)) = text.split_once("://") {
            let kind = match scheme.to_ascii_lowercase().as_str() {
                "https" => AddressKind::Https,
                "http" => AddressKind::Http,
                "ssh" | "git+ssh" | "ssh+git" => AddressKind::Ssh,
                "git" => AddressKind::Git,
                "file" => AddressKind::Folder,
                _ => return Err(AddressProblem::Unknown),
            };
            (kind, rest)
        } else if is_short_form_of_ssh(text) {
            (AddressKind::Ssh, text)
        } else {
            (AddressKind::Folder, text)
        };
        if kind == AddressKind::Folder {
            return Ok(Self {
                whole: text.to_owned(),
                kind,
                shown: text.into(),
                holds_a_secret: false,
            });
        }
        let (server, path) = match rest.find(['/', ':']).filter(|_| kind == AddressKind::Ssh) {
            // `ann:secret@server` has its colon before the sign.
            Some(end) if !rest.contains('@') => rest.split_at(end),
            _ => rest.split_at(rest.find('/').unwrap_or(rest.len())),
        };
        let (sign_in, server) = server.rsplit_once('@').unwrap_or(("", server));
        if server.is_empty() || server.starts_with(['-', '/', ':']) || sign_in.starts_with('-') {
            return Err(AddressProblem::OddSign);
        }
        let (name, password) = sign_in.split_once(':').unwrap_or((sign_in, ""));
        let is_http = matches!(kind, AddressKind::Http | AddressKind::Https);
        let is_token = is_http
            && (name.len() > LONGEST_NAME || TOKENS.iter().any(|token| name.starts_with(token)));
        let path = path.split(['?', '#']).next().unwrap_or(path);
        Ok(Self {
            whole: text.to_owned(),
            kind,
            shown: format!("{server}{path}").into(),
            holds_a_secret: !password.is_empty() || is_token,
        })
    }

    /// Returns how Git gets there.
    #[must_use]
    pub const fn kind(&self) -> AddressKind {
        self.kind
    }

    /// Returns the server and the path, without the name and the password of a sign-in.
    #[must_use]
    pub const fn shown(&self) -> &Foreign<String> {
        &self.shown
    }

    /// Proposes a name for the folder of the project, when the address has a plain one at its end.
    #[must_use]
    pub fn folder(&self) -> Option<&str> {
        let end = self.shown.raw().trim_end_matches(['/', '\\']);
        let end = end.strip_suffix("/.git").unwrap_or(end);
        let name = end.rsplit(['/', '\\', ':']).next().unwrap_or(end);
        let name = name.strip_suffix(".git").unwrap_or(name);
        let is_plain = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '-' | '_' | '.');
        let fits = !name.is_empty()
            && !name.starts_with(['.', '-'])
            && !name.ends_with('.')
            && name.chars().all(is_plain);
        fits.then_some(name)
    }

    /// Returns everything, for Git only.
    pub(crate) fn whole(&self) -> &str {
        &self.whole
    }
}

/// `name::address` is for the program `git-remote-name`.
///
/// <https://git-scm.com/docs/gitremote-helpers#_invocation>
fn names_a_program(text: &str) -> bool {
    let is_part =
        |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '+' | '-' | '.' | '_');
    text.split_once("::")
        .is_some_and(|(name, _)| name.chars().all(is_part))
}

/// In `server:path` a colon comes before the first slash. `C:\game` is a folder on Windows.
///
/// <https://git-scm.com/docs/git-clone#_git_urls>
fn is_short_form_of_ssh(text: &str) -> bool {
    let before_the_path = text.split(['/', '\\']).next().unwrap_or(text);
    let is_drive = cfg!(windows)
        && before_the_path
            .strip_suffix(':')
            .is_some_and(|drive| drive.len() == 1);
    !is_drive && text.split('/').next().unwrap_or(text).contains(':')
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.shown.fmt(f)
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Address({})", self.shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_shows_its_server_and_path_only() {
        for (text, kind, shown, folder) in [
            (
                " https://github.com/noor/island.git ",
                AddressKind::Https,
                "github.com/noor/island.git",
                Some("island"),
            ),
            (
                "https://github.com/noor/island?tab=readme#top",
                AddressKind::Https,
                "github.com/noor/island",
                Some("island"),
            ),
            (
                "https://noor@example.org:8443/island/",
                AddressKind::Https,
                "example.org:8443/island/",
                Some("island"),
            ),
            (
                "git@github.com:noor/island.git",
                AddressKind::Ssh,
                "github.com:noor/island.git",
                Some("island"),
            ),
            (
                "server:island",
                AddressKind::Ssh,
                "server:island",
                Some("island"),
            ),
            (
                "ssh://git@example.org:22/~noor/my%20game",
                AddressKind::Ssh,
                "example.org:22/~noor/my%20game",
                None,
            ),
            ("git://a.b/c", AddressKind::Git, "a.b/c", Some("c")),
            (
                "file:///srv/island.git",
                AddressKind::Folder,
                "file:///srv/island.git",
                Some("island"),
            ),
        ] {
            let address = Address::typed(text).expect(text);
            assert_eq!(address.kind(), kind, "{text}");
            assert_eq!(address.shown().raw(), shown, "{text}");
            assert_eq!(address.folder(), folder, "{text}");
        }
    }

    #[test]
    fn a_folder_of_this_computer_is_an_address() {
        let folder = std::env::temp_dir().join("games").join("island");
        let address = Address::typed(&folder.to_string_lossy()).expect("a full path");
        assert_eq!(address.kind(), AddressKind::Folder);
        assert_eq!(address.folder(), Some("island"));
    }

    #[test]
    fn what_git_should_not_get_is_refused() {
        for (text, problem) in [
            ("  ", AddressProblem::Empty),
            ("https://ann:secret@a.b/c", AddressProblem::HoldsASecret),
            ("ssh://ann:secret@a.b/c", AddressProblem::HoldsASecret),
            (
                "https://ghp_0123456789@github.com/a/b",
                AddressProblem::HoldsASecret,
            ),
            ("ext::sh -c evil", AddressProblem::NamesAProgram),
            ("hg::https://a.b/c", AddressProblem::NamesAProgram),
            ("::x", AddressProblem::NamesAProgram),
            ("ftp://a.b/c", AddressProblem::Unknown),
            ("island", AddressProblem::Unknown),
            ("../island", AddressProblem::Unknown),
            ("--upload-pack=evil", AddressProblem::OddSign),
            ("ssh://-oProxyCommand=evil/c", AddressProblem::OddSign),
            ("-oProxyCommand=evil:c", AddressProblem::OddSign),
            ("https://a.b/c\nd", AddressProblem::OddSign),
            ("https:///c", AddressProblem::OddSign),
        ] {
            assert_eq!(Address::typed(text), Err(problem), "{text}");
        }
    }

    #[test]
    fn no_text_of_an_address_has_its_password() {
        for text in [
            "https://ann:secret@a.b/c?key=secret",
            "ssh://ann:secret@a.b/c",
            "https://secret@a.b/c",
            "ann:secret@a.b/c",
        ] {
            let address = Address::from_git(text).expect(text);
            let shown = format!("{address} {address:?} {}", address.shown().raw());
            assert!(!shown.contains("secret"), "{shown}");
        }
    }
}
