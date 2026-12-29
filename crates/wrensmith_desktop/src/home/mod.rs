// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Leaves the home folder out of logs and reports, because it often holds a person's name.

#[cfg(test)]
mod tests;

use std::path::{Component, Path, PathBuf};

use wrensmith_project::Folders;

/// What can stand before a path. Windows writes the last two before one that it resolved.
const VERBATIM: [&str; 3] = ["", r"\\?\UNC", r"\\?\"];

/// Replaces the home folder of the user by `~`, in every way to write it that we can find.
///
/// Capitals and the kind of slash do not matter. That can hide a folder of someone else whose
/// name differs in capitals only, which does no harm.
#[derive(Clone, Debug, Default)]
pub(crate) struct HomeHider {
    /// The longest comes first, so that a part of it never hides the rest.
    homes: Vec<String>,
}

impl HomeHider {
    /// Finds the names of the home folder. This looks at the disk, so do it at the start.
    pub(crate) fn new(folders: &Folders) -> Self {
        let Some(home) = folders.home() else {
            return Self::default();
        };
        let mut homes = vec![home.to_owned()];
        if let Ok(real) = home.canonicalize() {
            // The system can name a folder in the home in another way than the home itself.
            // On Windows, the folder for temporary files often has a short name in it.
            for folder in [
                folders.temporary(),
                folders.settings(),
                folders.data(),
                folders.cache(),
                folders.logs(),
            ] {
                homes.extend(other_name(folder, &real));
            }
            homes.push(real);
        }
        Self::with_names(&homes)
    }

    pub(super) fn with_names(homes: &[PathBuf]) -> Self {
        let mut homes: Vec<_> = homes
            .iter()
            // A home of `/` would turn every path into nonsense.
            .filter(|home| {
                home.components()
                    .any(|part| matches!(part, Component::Normal(_)))
            })
            .map(|home| plain(&home.to_string_lossy()).to_owned())
            .collect();
        homes.sort_by(|one, other| other.len().cmp(&one.len()).then(one.cmp(other)));
        homes.dedup();
        Self { homes }
    }

    pub(crate) fn hide(&self, text: &str) -> String {
        let mut new = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(letter) = rest.chars().next() {
            let after = VERBATIM.iter().find_map(|before| {
                let path = rest.strip_prefix(before)?;
                self.homes.iter().find_map(|home| after_home(path, home))
            });
            if let Some(after) = after {
                new.push('~');
                rest = after;
            } else {
                new.push(letter);
                rest = rest.get(letter.len_utf8()..).unwrap_or_default();
            }
        }
        new
    }
}

/// Returns the name that `folder` uses for the home, when it is in there under another one.
fn other_name(folder: &Path, real_home: &Path) -> Option<PathBuf> {
    // The folder may not be there yet, and then one above it can still tell.
    folder.ancestors().find_map(|place| {
        let real = place.canonicalize().ok()?;
        let steps = real.strip_prefix(real_home).ok()?.components().count();
        // A link inside the home can lead to another depth, and then this is another folder.
        let home = place.ancestors().nth(steps)?;
        let is_home = home.canonicalize().is_ok_and(|real| real == real_home);
        is_home.then(|| home.to_owned())
    })
}

/// Drops what Windows puts before a resolved path, and a slash at the end.
fn plain(home: &str) -> &str {
    let home = home.strip_prefix(r"\\?\UNC").unwrap_or(home);
    let home = home.strip_prefix(r"\\?\").unwrap_or(home);
    home.trim_end_matches(is_slash)
}

const fn is_slash(letter: char) -> bool {
    matches!(letter, '/' | '\\')
}

/// Returns what follows the home folder when the text starts with it.
fn after_home<'a>(text: &'a str, home: &str) -> Option<&'a str> {
    let mut rest = text;
    let mut home = home.chars().peekable();
    while let Some(wanted) = home.next() {
        if is_slash(wanted) {
            while home.next_if(|next| is_slash(*next)).is_some() {}
            // `Debug` writes each slash of Windows twice.
            let after = rest.trim_start_matches(is_slash);
            if after.len() == rest.len() {
                return None;
            }
            rest = after;
        } else {
            let found = rest.chars().next()?;
            if found != wanted && !found.to_lowercase().eq(wanted.to_lowercase()) {
                return None;
            }
            rest = rest.get(found.len_utf8()..)?;
        }
    }
    // `/home/anna` is not in `/home/ann`.
    let name_goes_on = rest
        .chars()
        .next()
        .is_some_and(|next| next.is_alphanumeric() || matches!(next, '-' | '_'));
    (!name_goes_on).then_some(rest)
}
