// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files with one colour each, for the simple shapes of a scene.
//!
//! Bevy 0.20.1 has no text for a material inside a scene, so a scene names a file. Such a file never changes, so
//! a change of one shape cannot colour another one.

use std::fs;
use std::path::Path;

use crate::{Access, PathError, ProjectRoot, SaveError, save_in_project};

/// Where the files stand in the folder `assets` of a game.
const FOLDER: &str = "materials/";
const ENDING: &str = ".gltf";

/// More than any of the files has.
const MOST: u64 = 4096;

/// The file of a colour did not get into the project.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ColourError {
    /// The place is not in the project.
    #[error(transparent)]
    Place(#[from] PathError),
    /// The system did not write the file.
    #[error(transparent)]
    Save(#[from] SaveError),
    /// A file with this name is there and says something else.
    #[error("{0} is there already and is not this colour")]
    Taken(String),
}

/// Returns the file of a colour with its red, green and blue as sRGB has them, as a scene names it.
#[must_use]
pub fn file([red, green, blue]: [u8; 3]) -> String {
    format!("{FOLDER}{red:02x}{green:02x}{blue:02x}{ENDING}")
}

/// Returns the colour of such a file by its name.
#[must_use]
pub fn colour_of(file: &str) -> Option<[u8; 3]> {
    let digits = file.strip_prefix(FOLDER)?.strip_suffix(ENDING)?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [0, red, green, blue] = number.to_be_bytes() else {
        return None;
    };
    let colour = [red, green, blue];
    // A sign or a capital letter makes it another file.
    (self::file(colour) == file).then_some(colour)
}

/// Puts the file of a colour into the folder `assets` of a game, and returns its name there. One that is there
/// already stays, and it has to say the same.
///
/// # Errors
///
/// Returns an error when another file has the name, the place leads out of the project, or the system writes no
/// file.
pub fn bring(root: &ProjectRoot, assets: &Path, colour: [u8; 3]) -> Result<String, ColourError> {
    let name = file(colour);
    let place = root.resolve(assets.join(&name))?;
    let text = text(colour);
    // Checked again right before the file gets its name.
    let is_free = || Ok::<_, ColourError>(!place.absolute().exists());
    if is_free()? {
        save_in_project(&place, text.as_bytes(), Access::LikeOtherFiles, is_free)?;
    }
    if says(place.absolute(), &text) {
        Ok(name)
    } else {
        Err(ColourError::Taken(name))
    }
}

/// What stands in the place of the file of a colour.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Found {
    /// The file of this colour.
    Right,
    /// No file. [`bring`] makes it.
    Nothing,
    /// A file that says something else, or one that nobody can read.
    Other,
}

/// Looks whether the file of a colour is there, and says what it should.
#[must_use]
pub fn look(root: &ProjectRoot, assets: &Path, colour: [u8; 3]) -> Found {
    let Ok(place) = root.resolve(assets.join(file(colour))) else {
        return Found::Other;
    };
    if says(place.absolute(), &text(colour)) {
        Found::Right
    } else if place.absolute().exists() {
        Found::Other
    } else {
        Found::Nothing
    }
}

/// Whether a file has this text. Git can have given it the ends of lines of Windows.
fn says(file: &Path, text: &str) -> bool {
    let is_small = fs::metadata(file).is_ok_and(|about| about.is_file() && about.len() <= MOST);
    is_small && fs::read_to_string(file).is_ok_and(|found| found.replace("\r\n", "\n") == text)
}

/// Writes a glTF file with only a material.
///
/// NOTE: glTF 2.0, 3.9.2: `baseColorFactor` is an amount of light. Six digits are the same on each system and give
/// the same colour back.
fn text(colour: [u8; 3]) -> String {
    let [red, green, blue] = colour.map(|part| {
        let part = f64::from(part) / 255.;
        if part <= 0.040_45 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    format!(
        r#"{{
  "asset": {{ "version": "2.0" }},
  "materials": [
    {{
      "pbrMetallicRoughness": {{
        "baseColorFactor": [{red:.6}, {green:.6}, {blue:.6}, 1],
        "metallicFactor": 0,
        "roughnessFactor": 0.5
      }}
    }}
  ]
}}
"#
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{ColourError, Found, bring, colour_of, file, look};
    use crate::ProjectRoot;

    const ORANGE: [u8; 3] = [0xff, 0x88, 0x00];

    #[test]
    fn a_name_says_its_colour() {
        assert_eq!(file(ORANGE), "materials/ff8800.gltf");
        assert_eq!(colour_of("materials/ff8800.gltf"), Some(ORANGE));
        for other in [
            "materials/FF8800.gltf",
            "materials/+f8800.gltf",
            "materials/f8800.gltf",
            "materials/1ff8800.gltf",
            "materials/wood.gltf",
            "ff8800.gltf",
        ] {
            assert_eq!(colour_of(other), None, "{other}");
        }
    }

    #[test]
    fn a_file_comes_once_and_is_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let root = ProjectRoot::open(folder.path()).unwrap();
        let assets = Path::new("game/assets");
        let place = folder.path().join("game/assets/materials/ff8800.gltf");
        assert_eq!(look(&root, assets, ORANGE), Found::Nothing);
        let name = bring(&root, assets, ORANGE).unwrap();
        assert_eq!(look(&root, assets, ORANGE), Found::Right);
        assert_eq!(name, "materials/ff8800.gltf");
        let text = fs::read_to_string(&place).unwrap();
        assert!(text.contains("[1.000000, 0.246201, 0.000000, 1]"), "{text}");
        bring(&root, assets, ORANGE).unwrap();
        fs::write(&place, text.replace('\n', "\r\n")).unwrap();
        bring(&root, assets, ORANGE).unwrap();
        let other = text.replace("0.5", "0.9");
        fs::write(&place, &other).unwrap();
        assert_eq!(look(&root, assets, ORANGE), Found::Other);
        let taken = bring(&root, assets, ORANGE).unwrap_err();
        assert!(matches!(taken, ColourError::Taken(_)), "{taken}");
        assert_eq!(fs::read_to_string(&place).unwrap(), other);
    }
}
