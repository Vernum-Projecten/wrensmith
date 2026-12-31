// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The game that the person trusts, and the mark of its folder for the engine.

use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use semver::Version;
use wrensmith_link::message::ProjectFolder;
use wrensmith_project::trust::{TrustEnded, TrustedProject};

use super::Why;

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
    pub(super) project: TrustedProject,
    /// The folder of the game, as `cargo run` has it.
    pub(super) place: PathBuf,
    pub(super) bevy: Version,
}

impl Trusted {
    /// Marks the folder for the engine, or says why the engine cannot have it.
    pub(super) fn folder(&self) -> Result<ProjectFolder, Why> {
        // The error has the path of the folder, which says who the person is.
        let place = self.project.root().resolve(&self.place);
        let place = place.map_err(|error| Why::project(&error))?;
        let mut pauses = LOOKS.into_iter();
        let mark = loop {
            match (self.project.mark_of(&place), pauses.next()) {
                // The system can know more in a moment, such as the name of a disk that just came.
                (Err(TrustEnded::Closed), Some(pause)) => thread::sleep(pause),
                (mark, _) => break mark.map_err(Why::Trust)?,
            }
        };
        ProjectFolder::new(&self.place, mark).map_err(|error| Why::project(&error))
    }
}
