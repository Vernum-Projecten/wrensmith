// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the library of a game is the one of this Wrensmith.

use semver::Version;
use wrensmith_place::ProjectRoot;

use super::{LoaderSource, ProposeError, TextChange, Wish, dependency, read_text};
use crate::look::Game;
use crate::look::read::FileProblemKind;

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
