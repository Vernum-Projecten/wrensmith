// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder of a game, as the engine gets it. Nothing else gives it one.

use std::path::PathBuf;

use gpui_kit::{App, Task};
use semver::Version;
use wrensmith_link::message::ProjectFolder;
use wrensmith_project::bevy::SUPPORTED;
use wrensmith_project::look::{BevyVersion, Game};
use wrensmith_project::trust::{TrustEnded, TrustedProject};

use crate::tasks;

/// A game that the person trusts.
#[derive(Clone, Eq, PartialEq)]
pub(super) struct Trusted {
    project: TrustedProject,
    /// The folder of the game, as `cargo run` has it.
    pub(super) place: PathBuf,
    pub(super) bevy: Version,
}

impl Trusted {
    /// Returns nothing when the manifest has no folder, which no look finds.
    pub(super) fn new(project: &TrustedProject, game: &Game) -> Option<Self> {
        // As `cargo run` does it, the files of a game are beside its `Cargo.toml`.
        let place = game.manifest.absolute().parent()?;
        Some(Self {
            project: project.clone(),
            place: place.to_owned(),
            bevy: match &game.bevy.version {
                BevyVersion::Exact(version) => version.clone(),
                // Without a lock file Cargo takes the newest one that fits, and the engine too.
                BevyVersion::Wanted(_) | BevyVersion::Unknown => SUPPORTED,
            },
        })
    }

    /// Looks whether the answer of the person still holds, and only then returns the folder, with the
    /// mark that it has now.
    ///
    /// Another folder can take its place at any moment, so ask each time.
    pub(super) fn folder(&self, cx: &App) -> Task<Result<ProjectFolder, TrustEnded>> {
        let (project, place) = (self.project.clone(), self.place.clone());
        let look = move || {
            project.still_holds()?;
            // The folder of the project is there, so only the one of the game can be missing.
            let Ok(inside) = project.root().resolve(&place) else {
                return Err(TrustEnded::Closed);
            };
            let mark = project.mark_of(&inside)?;
            ProjectFolder::new(place, mark).or(Err(TrustEnded::Closed))
        };
        tasks::on_own_thread("folder", look, cx)
    }
}
