// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps a flat picture out of the light from a picture of the sky. The whole game ends with one there.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::Path;

use ktx2::Header;
use wrensmith_link::Trouble;
use wrensmith_link::message::{ReasonCode, Refusal, Text};
use wrensmith_project::{ProjectRoot, scenes};

/// Refuses the first of these pictures that has no six sides. It reads files, so call it on a thread for that.
pub(super) fn check(project: &ProjectRoot, pictures: &BTreeSet<String>) -> Result<(), Refusal> {
    let mut pictures = pictures.iter();
    let wrong = pictures.find(|picture| has_no_six_sides(project, picture));
    wrong.map_or(Ok(()), |picture| Err(refuse(picture)))
}

/// Whether it is certain. The 3D view looks at the others when it has them.
fn has_no_six_sides(project: &ProjectRoot, picture: &str) -> bool {
    // A part of a model, such as `sky.glb#Texture0`.
    if picture.contains('#') {
        return false;
    }
    let kind = Path::new(picture).extension().unwrap_or_default();
    match kind.to_string_lossy().to_ascii_lowercase().as_str() {
        "ktx2" => read_header(project, picture)
            .is_some_and(|header| header.face_count != 6 || header.layer_count > 1),
        // These two can hold a cube as well, and are rare.
        "dds" | "basis" => false,
        // No other kind of picture that Bevy reads has more than one side.
        _ => true,
    }
}

fn read_header(project: &ProjectRoot, picture: &str) -> Option<Header> {
    let place = project.resolve(format!("{}/{picture}", scenes::ASSETS));
    let mut start = [0; Header::LENGTH];
    place.ok()?.open().ok()?.read_exact(&mut start).ok()?;
    Header::from_bytes(&start).ok()
}

fn refuse(picture: &str) -> Refusal {
    let text = format!(
        "{picture} is no picture with the six sides of a cube. `EnvironmentMapLight` needs one, such as a KTX2 file \
         that was made as a cube map, and the whole game ends with another picture there."
    );
    let trouble = Trouble::new(ReasonCode::PictureOfWrongShape, text)
        .with("EnvironmentMapLight")
        .with("cube");
    Refusal::EditRefused {
        edit: 0,
        problem: Text::shortened(&trouble.text),
        line: None,
        reason: Some(trouble.into_reason()),
    }
}
