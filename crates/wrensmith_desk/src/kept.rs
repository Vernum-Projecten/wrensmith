// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::Path;

use tracing::warn;
use wrensmith_link::message::PathInProject;
use wrensmith_project::{ProjectPath, ProjectRoot};
use wrensmith_scene::file::{self, Belongs, Recovered, Recovery};

use crate::disk;

/// A scene with unsaved edits that an earlier desk kept.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub struct Kept {
    /// The scene.
    pub scene: PathInProject,
    /// Whether another project can have been in this folder when the edits were kept. Some disks do not tell.
    pub is_perhaps_of_another_project: bool,
}

/// Lists the scenes of a project that have unsaved edits in the folder for recovery data, sorted by name.
///
/// [`LoadScene`](wrensmith_link::message::LoadScene) opens one with these edits, also when its file is gone. So ask
/// before the scenes are open, or leave out the open ones. Everything that tells a person about kept work asks this, so
/// two places never say different things. The edits of a project go along when its folder moves on its disk. Those of another
/// project that was in the same place before are left out, and stay where they are. It waits for the disk.
///
/// # Errors
///
/// Returns what the system answered about the folder, unless there is none yet.
pub fn kept_scenes(recovery: &Path, project: &ProjectRoot) -> io::Result<Vec<Kept>> {
    let mut scenes = Vec::new();
    for file in Recovery::left_behind(recovery)? {
        match Recovery::read(&file) {
            Ok(found) => {
                scenes.extend(scene_of(&file, &found, project));
            }
            // Nobody knows whose it is. Whoever opens that scene hears of it.
            Err(error) => warn!(%error, "kept edits of a scene cannot be read"),
        }
    }
    // Opening the scene takes the sure ones, which stand first.
    scenes.sort();
    scenes.dedup_by(|next, first| next.scene == first.scene);
    Ok(scenes)
}

/// Returns the scene when it belongs to this project and the file does not have all of it. `data` is the file with the
/// edits.
fn scene_of(data: &Path, found: &Recovered, project: &ProjectRoot) -> Option<Kept> {
    let file = Path::new(&found.file);
    // Without an identity of its project it has the full path.
    let inside = file.strip_prefix(project.folder()).unwrap_or(file);
    let place = project.resolve(inside).ok()?;
    let name = disk::name_of(&place, project);
    let belongs = name.belongs(data)?;
    // A link can lead to another place since.
    let is_it = name.is(&found.file);
    let is_unsaved = found.scene.has_unsaved_edits() && !is_in_the_file(found, &place);
    let scene = (is_it && is_unsaved).then(|| PathInProject::new(&place).ok())??;
    Some(Kept {
        scene,
        is_perhaps_of_another_project: belongs == Belongs::Perhaps,
    })
}

/// Whether the crash came after a save.
fn is_in_the_file(found: &Recovered, place: &ProjectPath) -> bool {
    file::read(place).is_ok_and(|text| text == found.scene.document().write())
}
