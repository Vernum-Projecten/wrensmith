// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wrensmith_project::{Foreign, Links, open_real_file};

/// Something of a project that a checkpoint does not have. A restore never touches it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeftOut {
    /// The file, or the folder with everything in it, from the folder of the project.
    pub path: Foreign<PathBuf>,
    /// Why.
    pub why: Why,
}

/// Why something is not in a checkpoint.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Why {
    /// A `.gitignore`, or another file with such rules, names it.
    Ignored,
    /// A program can make it again, such as `target` of Cargo. It says so with a `CACHEDIR.TAG`.
    Cache,
    /// Its name is one of those that hold passwords and keys, such as `.env`.
    Secret,
    /// It belongs to Git or another program that keeps versions.
    History,
    /// It is another repository inside the project, such as a submodule. It has its own history.
    AnotherRepository,
    /// It belongs to Wrensmith itself.
    OfTheApp,
    /// It is no file, folder or link, for example a socket.
    NotAFile,
    /// The system did not let us read it. It is possibly open in another program.
    Unreadable,
    /// It was there when we looked, and gone before we read it.
    Vanished,
    /// A program wrote to it the whole time, so what we read would be a mix of two states.
    KeepsChanging,
}

/// The first line of the file with which a program marks a folder as a cache.
/// <https://bford.info/cachedir/>
const CACHE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// The name of that file.
const CACHE_TAG: &str = "CACHEDIR.TAG";

/// How our folder for the files of a restore starts.
pub(crate) const RESTORING: &str = ".wrensmith-restoring-";

/// Says whether a name stands for something that is never recorded, wherever it lies.
pub(super) fn by_name(name: &OsStr, is_first: bool, is_folder: bool) -> Option<Why> {
    // Git on macOS and Windows takes `.GIT` for its folder too.
    let name = name.to_string_lossy().to_lowercase();
    let is_ours = name.starts_with(RESTORING)
        || name.ends_with(".wrensmith-tmp")
        || is_first && name == ".wrensmith";
    if is_ours {
        return Some(Why::OfTheApp);
    }
    match &*name {
        ".git" | ".jj" | ".hg" | ".svn" | ".bzr" => Some(Why::History),
        _ if !is_folder && is_secret(&name) => Some(Why::Secret),
        _ => None,
    }
}

/// Says whether files of this name usually hold a secret.
fn is_secret(name: &str) -> bool {
    // An editor puts such an end on the copy that it makes.
    let name = name.trim_end_matches('~');
    let copies = [".bak", ".old", ".orig", ".swp"];
    let name = copies
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name);
    if let Some(rest) = name.strip_prefix(".env") {
        let is_example = [".example", ".sample", ".template", ".dist"]
            .iter()
            .any(|end| rest.ends_with(end));
        return (rest.is_empty() || rest == "rc" || rest.starts_with('.')) && !is_example;
    }
    let named = [
        ".netrc",
        "_netrc",
        ".npmrc",
        ".pypirc",
        ".git-credentials",
        ".credentials.json",
        "auth.json",
        "credentials",
        "credentials.toml",
        "id_rsa",
        "id_dsa",
        "id_ecdsa",
        "id_ecdsa_sk",
        "id_ed25519",
        "id_ed25519_sk",
    ];
    let ends = [".pem", ".p12", ".pfx", ".jks", ".keystore", ".p8", ".ppk"];
    named.contains(&name) || ends.iter().any(|end| name.ends_with(end))
}

/// Says why a folder is left out as a whole, from what lies in it.
pub(super) fn by_contents(folder: &Path, names: &[std::ffi::OsString]) -> Option<Why> {
    let has = |name: &str| names.iter().any(|found| found.eq_ignore_ascii_case(name));
    // Git also takes a folder for a repository that looks like the inside of `.git`.
    if has(".git") || has("HEAD") && has("refs") && (has("objects") || has("commondir")) {
        return Some(Why::AnotherRepository);
    }
    (has(CACHE_TAG) && is_cache(folder)).then_some(Why::Cache)
}

/// Says whether a program marked a folder as a cache.
pub(crate) fn is_cache(folder: &Path) -> bool {
    use std::io::Read as _;
    let mut start = [0; CACHE.len()];
    open_real_file(&folder.join(CACHE_TAG), Links::Refuse)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok()
        && start == CACHE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_known_by_their_name() {
        let why = |name: &str| by_name(name.as_ref(), false, false);
        for name in [
            ".env",
            ".ENV",
            ".env.local",
            ".env~",
            ".env.local.bak",
            ".envrc",
            "id_rsa",
            "id_dsa",
            "putty.ppk",
            "credentials",
            "release.keystore",
            "a.pem",
        ] {
            assert_eq!(why(name), Some(Why::Secret), "{name}");
        }
        for name in [
            ".env.example",
            ".environment",
            ".env.example~",
            "env",
            "credentials.rs",
            "keys.rs",
            "auth.rs",
            "door.key",
        ] {
            assert_eq!(why(name), None, "{name}");
        }
        assert_eq!(by_name(".env".as_ref(), false, true), None);
        assert_eq!(why(".Git"), Some(Why::History));
        assert_eq!(why(".wrensmith"), None);
        assert_eq!(
            by_name(".wrensmith".as_ref(), true, true),
            Some(Why::OfTheApp)
        );
    }
}
