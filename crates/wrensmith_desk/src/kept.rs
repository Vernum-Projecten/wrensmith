// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::Path;

use tracing::warn;
use wrensmith_link::message::PathInProject;
use wrensmith_project::{ProjectPath, ProjectRoot};
use wrensmith_scene::file::{self, Recovered, Recovery};

use crate::disk::name_of;

/// Lists the scenes of a project that have unsaved edits in the folder for recovery data, sorted by name.
///
/// [`LoadScene`](wrensmith_link::message::LoadScene) opens one with these edits, also when its file is gone. So ask
/// before the scenes are open, or leave out the open ones. Everything that tells a person about kept work asks this, so
/// two places never say different things. It waits for the disk.
///
/// # Errors
///
/// Returns what the system answered about the folder, unless there is none yet.
pub fn kept_scenes(recovery: &Path, project: &ProjectRoot) -> io::Result<Vec<PathInProject>> {
    let mut scenes = Vec::new();
    for file in Recovery::left_behind(recovery)? {
        match Recovery::read(&file) {
            Ok(found) => scenes.extend(scene_of(&found, project)),
            // Nobody knows whose it is. Whoever opens that scene hears of it.
            Err(error) => warn!(%error, "kept edits of a scene cannot be read"),
        }
    }
    scenes.sort();
    Ok(scenes)
}

/// Returns the scene when it belongs to this project and the file does not have all of it.
fn scene_of(found: &Recovered, project: &ProjectRoot) -> Option<PathInProject> {
    let inside = Path::new(&found.file).strip_prefix(project.folder()).ok()?;
    let place = project.resolve(inside).ok()?;
    // A link can lead to another place since.
    let is_it = name_of(&place) == found.file;
    let is_unsaved = found.scene.has_unsaved_edits() && !is_in_the_file(found, &place);
    (is_it && is_unsaved).then(|| PathInProject::new(&place).ok())?
}

/// Whether the crash came after a save.
fn is_in_the_file(found: &Recovered, place: &ProjectPath) -> bool {
    file::read(place).is_ok_and(|text| text == found.scene.document().write())
}
