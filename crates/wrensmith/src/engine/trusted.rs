// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The game that the person trusts, and its folder for the engine. Nothing else gives it one.

use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use gpui_kit::{App, AppContext, Task};
use semver::Version;
use wrensmith_link::message::ProjectFolder;
use wrensmith_project::bevy::SUPPORTED;
use wrensmith_project::look::{BevyVersion, Game};
use wrensmith_project::trust::{TrustEnded, TrustedProject};

use super::Why;
use crate::tasks;

/// How long the disk may take to say whether the folder of the game is there.
const DISK: Duration = Duration::from_secs(60);

/// How long to wait before each new look at a folder that the system does not open now.
const LOOKS: [Duration; 4] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
];

/// The game, as long as the person trusts it.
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

    /// Returns the folder with the mark that it has now, when the answer of the person still holds. Another
    /// folder can take its place at any moment, so ask each time.
    ///
    /// Without a reason in the error, the project has to look at its folder and possibly ask.
    pub(super) fn folder(&self, cx: &App) -> Task<Result<ProjectFolder, Option<Why>>> {
        let limit = cx.background_executor().timer(DISK);
        let game = self.clone();
        let look = tasks::on_own_thread("folder", move || game.look(), cx);
        cx.background_spawn(async move {
            let found = tasks::within(limit, look).await;
            found.unwrap_or(Err(Some(Why::SilentDisk)))
        })
    }

    fn look(&self) -> Result<ProjectFolder, Option<Why>> {
        self.project.still_holds().or(Err(None))?;
        // The error has the path of the folder, which says who the person is.
        let refused = |error: &dyn std::error::Error| Some(Why::project(error));
        let place = self.project.root().resolve(&self.place);
        let place = place.map_err(|error| refused(&error))?;
        let mut pauses = LOOKS.into_iter();
        let mark = loop {
            match (self.project.mark_of(&place), pauses.next()) {
                // The system can know more in a moment, such as the name of a disk that just came.
                (Err(TrustEnded::Closed), Some(pause)) => thread::sleep(pause),
                (mark, _) => break mark.or(Err(None))?,
            }
        };
        ProjectFolder::new(&self.place, mark).map_err(|error| refused(&error))
    }
}
