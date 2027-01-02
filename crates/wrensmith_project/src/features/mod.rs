// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The features of its crates that a game turns on in its `Cargo.toml`, such as those of Bevy.
//!
//! [`propose`] changes nothing. Show the person the [`TextChange`], and call [`TextChange::write`] after a yes.

#[cfg(test)]
mod tests;
mod text;

use std::path::Path;

use semver::Version;
use toml_edit::Value;
use wrensmith_place::ProjectRoot;

use self::text::{Put, put_in};
use crate::loader::{CRATE, LoaderSource, ProposeError, TextChange, read_text};
use crate::look::Game;
use crate::look::read::FileProblemKind;

/// The features that a crate has to have.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Wanted {
    /// The name of the crate.
    pub of: &'static str,
    /// The names of its features.
    pub features: Vec<String>,
    /// Whether a game without the crate gets none of it. Otherwise the person has to do it.
    pub may_be_missing: bool,
}

/// What a game needs so that its crates have some features.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Features {
    /// Its `Cargo.toml` names all of them already.
    AreThere,
    /// This change turns them on.
    Change(TextChange),
    /// Only the person can do this. It names everything that is missing, because the app then writes nothing.
    ByHand(Vec<ByHand>),
    /// The library of the game is from an older Wrensmith, and Cargo refuses a feature that it does not have.
    /// [`library`](crate::loader::library) gives the game the newer one.
    OlderLibrary {
        /// The version that the game names.
        from: Version,
        /// The version of this Wrensmith.
        to: Version,
    },
}

/// What a person does for the features of one crate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ByHand {
    /// `cargo add` turns them on, and finds the place for the crate.
    Add {
        /// The name of the crate.
        of: &'static str,
        /// The names of the features.
        features: Vec<String>,
    },
    /// The line of the crate is written in a way that Cargo does not take either.
    Line {
        /// The name of the crate.
        of: &'static str,
        /// The names of the features.
        features: Vec<String>,
    },
    /// Our library is not on crates.io, and its line may be a fork, a branch, a commit, a folder or a newer version.
    Library {
        /// The names of the features.
        features: Vec<String>,
        /// The whole line that belongs to this Wrensmith.
        ours: String,
    },
}

/// Finds what has to change so that the crates of a game have some features. All of it is one change.
///
/// It reads a file, so call it in a background task.
///
/// # Errors
///
/// Returns a [`ProposeError`] when the `Cargo.toml` of the game cannot be read.
pub fn propose(
    root: &ProjectRoot,
    game: &Game,
    wanted: &[Wanted],
    source: &LoaderSource,
) -> Result<Features, ProposeError> {
    let before = manifest(root, game)?;
    // The opened folder has the lines that its packages share, and it can be the game itself.
    let shared = Path::new("Cargo.toml");
    let workspace = if game.manifest.relative() == shared {
        before.clone()
    } else {
        read_text(root, shared)?.unwrap_or_default()
    };
    let mut after = before.clone();
    let mut asks = Vec::new();
    let mut is_by_hand = false;
    let mut older = None;
    for one in wanted {
        let names: Vec<&str> = one.features.iter().map(String::as_str).collect();
        let put = put_in(&after, &workspace, one.of, &names, source);
        let put = put.map_err(|problem| broken(game, problem))?;
        match &put {
            Put::Text(text) => after.clone_from(text),
            Put::IsThere => continue,
            Put::NoCrate if one.may_be_missing => continue,
            Put::NoCrate | Put::OwnLine => is_by_hand = true,
            Put::OlderLibrary(from) => older = Some(from.clone()),
        }
        asks.push((one, put == Put::OwnLine));
    }
    if let (Some(from), LoaderSource::Release(to)) = (older, source) {
        let to = to.clone();
        return Ok(Features::OlderLibrary { from, to });
    }
    Ok(if is_by_hand {
        let lines = asks.into_iter().map(|(one, is_own)| {
            let (of, features) = (one.of, one.features.clone());
            if of == CRATE {
                let ours = line_of(source, &features);
                ByHand::Library { features, ours }
            } else if is_own {
                ByHand::Line { of, features }
            } else {
                ByHand::Add { of, features }
            }
        });
        Features::ByHand(lines.collect())
    } else if after == before {
        Features::AreThere
    } else {
        Features::Change(change(game, before, after))
    })
}

/// Writes the whole line of our library.
fn line_of(source: &LoaderSource, features: &[String]) -> String {
    let mut value = source.value();
    if let Value::InlineTable(table) = &mut value {
        table.insert(
            "features",
            features.iter().map(String::as_str).collect::<Value>(),
        );
        table.fmt();
    }
    format!("{CRATE} = {value}")
}

fn manifest(root: &ProjectRoot, game: &Game) -> Result<String, ProposeError> {
    let text = read_text(root, game.manifest.relative())?;
    text.ok_or_else(|| broken(game, FileProblemKind::Missing))
}

fn broken(game: &Game, problem: FileProblemKind) -> ProposeError {
    ProposeError::File {
        file: game.manifest.relative().to_owned(),
        problem,
    }
}

fn change(game: &Game, before: String, after: String) -> TextChange {
    TextChange {
        file: game.manifest.relative().to_owned(),
        before,
        after,
    }
}
