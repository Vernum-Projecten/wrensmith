// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the library of a game is the one of this Wrensmith.

use semver::Version;
use wrensmith_place::ProjectRoot;

use super::{LoaderSource, ProposeError, TextChange, Wish, dependency, read_text};
use crate::look::Game;
use crate::look::read::FileProblemKind;

/// The last version of the library that leaves the lists of values in a scene out (ADR 0062).
const LAST_WITHOUT_LISTS: &str = "0.2.0-alpha.3";

/// How the library that a game names fits this Wrensmith.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Library {
    /// It is the one of this Wrensmith.
    Fits,
    /// The game names no version that the app can compare. The person wrote the line in another way, or there is none.
    Unknown,
    /// It is from an older Wrensmith.
    Older {
        /// The version that the game names.
        from: Version,
        /// The version of this Wrensmith.
        to: Version,
        /// What gives the game the newer one.
        change: TextChange,
    },
    /// It is from a newer Wrensmith, and stays.
    Newer {
        /// The version that the game names.
        from: Version,
    },
}

impl Library {
    /// Whether the game reads the lists of values in a scene. Nothing when nobody knows its version.
    #[must_use]
    pub fn reads_lists(&self) -> Option<bool> {
        let this = || env!("CARGO_PKG_VERSION").parse().ok();
        let has: Version = match self {
            // A build that is not released still has the number of the last release, and so has the library of that one.
            Self::Fits => this()?,
            Self::Newer { from } | Self::Older { from, .. } => from.clone(),
            Self::Unknown => return None,
        };
        let last: Version = LAST_WITHOUT_LISTS.parse().ok()?;
        Some(has > last)
    }
}

/// Finds out whether the library that a game names fits this Wrensmith. It changes nothing.
///
/// Only a line from our repository with the tag of a version counts. A folder, a branch or another name is the choice
/// of the person. It reads one file, so call it in a background task.
///
/// # Errors
///
/// Returns a [`ProposeError`] when the `Cargo.toml` of the game cannot be read.
pub fn library(
    root: &ProjectRoot,
    game: &Game,
    source: &LoaderSource,
) -> Result<Library, ProposeError> {
    let (LoaderSource::Release(to), Some(Wish::Add)) = (source, Wish::of(game)) else {
        return Ok(Library::Unknown);
    };
    let file = game.manifest.relative();
    let broken = |problem| ProposeError::File {
        file: file.to_owned(),
        problem,
    };
    let before = read_text(root, file)?.ok_or_else(|| broken(FileProblemKind::Missing))?;
    let Some(from) = dependency::version(&before).map_err(broken)? else {
        return Ok(Library::Unknown);
    };
    if from > *to {
        return Ok(Library::Newer { from });
    }
    let change = dependency::add(&before, source).map_err(broken)?;
    Ok(change.map_or(Library::Fits, |after| Library::Older {
        from,
        to: to.clone(),
        change: TextChange {
            file: file.to_owned(),
            before,
            after,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_reads_lists_since_the_version_that_got_them() {
        let older = |from: &str| Library::Older {
            from: from.parse().unwrap(),
            to: Version::new(0, 3, 0),
            change: TextChange {
                file: "Cargo.toml".into(),
                before: String::new(),
                after: String::new(),
            },
        };
        for (library, reads) in [
            (older("0.1.0"), Some(false)),
            (older("0.2.0-alpha.3"), Some(false)),
            (older("0.2.0"), Some(true)),
            (
                Library::Fits,
                Some(env!("CARGO_PKG_VERSION") != "0.2.0-alpha.3"),
            ),
            (Library::Unknown, None),
        ] {
            assert_eq!(library.reads_lists(), reads, "{library:?}");
        }
    }
}
