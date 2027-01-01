// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::Path;

use tracing::warn;
use wrensmith_link::message::PathInProject;
use wrensmith_project::{ProjectPath, ProjectRoot, trust};
use wrensmith_scene::file::{self, Belongs, Recovered, Recovery, SceneName};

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
/// two places never say different things. Edits of another project that was in the same place before are left out, and
/// stay where they are. It waits for the disk.
///
/// # Errors
///
/// Returns what the system answered about the folder, unless there is none yet.
pub fn kept_scenes(recovery: &Path, project: &ProjectRoot) -> io::Result<Vec<Kept>> {
    let identity = trust::identity(project);
    let mut scenes = Vec::new();
    for file in Recovery::left_behind(recovery)? {
        match Recovery::read(&file) {
            Ok(found) => {
                let name = SceneName::new(found.file.as_str(), identity.clone());
                let belongs = name.belongs(&file);
                let scene =
                    belongs.and_then(|belongs| scene_of(&found, project).zip(Some(belongs)));
                scenes.extend(scene.map(|(scene, belongs)| Kept {
                    scene,
                    is_perhaps_of_another_project: belongs == Belongs::Perhaps,
                }));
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

/// Returns the scene when it belongs to this project and the file does not have all of it.
fn scene_of(found: &Recovered, project: &ProjectRoot) -> Option<PathInProject> {
    let inside = Path::new(&found.file).strip_prefix(project.folder()).ok()?;
    let place = project.resolve(inside).ok()?;
    // A link can lead to another place since.
    let is_it = place.absolute().display().to_string() == found.file;
    let is_unsaved = found.scene.has_unsaved_edits() && !is_in_the_file(found, &place);
    (is_it && is_unsaved).then(|| PathInProject::new(&place).ok())?
}

/// Whether the crash came after a save.
fn is_in_the_file(found: &Recovered, place: &ProjectPath) -> bool {
    file::read(place).is_ok_and(|text| text == found.scene.document().write())
}
