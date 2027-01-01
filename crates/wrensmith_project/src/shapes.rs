// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The file with simple shapes, such as a cube. Bevy 0.20.1 has no text for such a shape in a scene, so a game that
//! uses one gets this model among its own.

use std::path::Path;

use crate::{Access, PathError, ProjectRoot, SaveError, save_in_project};

/// Where the file stands in the folder `assets` of a game, as a scene names it.
///
/// A later version with more shapes needs another name, because an existing file is never replaced.
pub const FILE_IN_ASSETS: &str = "models/shapes.gltf";

const SHAPES: &[u8] = include_bytes!("shapes.gltf");

/// The shapes did not get into the project.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ShapesError {
    /// The place is not in the project.
    #[error(transparent)]
    Place(#[from] PathError),
    /// The system did not write the file.
    #[error(transparent)]
    Save(#[from] SaveError),
}

/// Puts the file with the shapes into the folder `assets` of a game. One that is there stays as it is, because a
/// person can have changed it.
///
/// # Errors
///
/// Returns an error when the place leads out of the project, or the system writes no file.
pub fn bring(root: &ProjectRoot, assets: &Path) -> Result<(), ShapesError> {
    let place = root.resolve(assets.join(FILE_IN_ASSETS))?;
    // Checked again right before the file gets its name.
    let is_free = || Ok::<_, ShapesError>(!place.absolute().exists());
    if is_free()? {
        save_in_project(&place, SHAPES, Access::LikeOtherFiles, is_free)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{FILE_IN_ASSETS, SHAPES, bring};
    use crate::ProjectRoot;

    #[test]
    fn the_file_comes_once_and_a_changed_one_stays() {
        let folder = tempfile::tempdir().unwrap();
        let root = ProjectRoot::open(folder.path()).unwrap();
        let assets = Path::new("game/assets");
        let file = folder.path().join(assets).join(FILE_IN_ASSETS);
        bring(&root, assets).unwrap();
        assert_eq!(fs::read(&file).unwrap(), SHAPES);
        fs::write(&file, "mine").unwrap();
        bring(&root, assets).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "mine");
    }
}
