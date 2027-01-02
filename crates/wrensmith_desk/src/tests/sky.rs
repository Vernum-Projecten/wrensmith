// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A picture that would end the game comes into no scene, whoever asks.

use std::fs;

use ktx2::{Format, Header, Index};
use wrensmith_link::message::{
    ReasonCode, Refusal, SceneEdit, SceneEdited, Text, ThingHolder, ThingNumber, ThingPlace,
};

use super::{App, Outcome, Place, command, scene};
use crate::DeskError;

const LIGHT: &str = "bevy_light::probe::EnvironmentMapLight";

fn header(faces: u32) -> [u8; Header::LENGTH] {
    Header {
        format: Some(Format::R8G8B8A8_SRGB),
        type_size: 1,
        pixel_width: 4,
        pixel_height: 4,
        pixel_depth: 0,
        layer_count: 0,
        face_count: faces,
        level_count: 1,
        supercompression_scheme: None,
        index: Index {
            dfd_byte_offset: 0,
            dfd_byte_length: 0,
            kvd_byte_offset: 0,
            kvd_byte_length: 0,
            sgd_byte_offset: 0,
            sgd_byte_length: 0,
        },
    }
    .as_bytes()
}

fn with_pictures(text: &str) -> Outcome<(Place, App)> {
    let place = Place::with(text)?;
    fs::write(place.file().with_file_name("six.ktx2"), header(6))?;
    fs::write(place.file().with_file_name("flat.ktx2"), header(1))?;
    let app = place.start()?;
    Ok((place, app))
}

fn is_refused(answer: &Result<SceneEdited, DeskError>) -> bool {
    let Err(DeskError::Refused(Refusal::EditRefused {
        reason: Some(reason),
        ..
    })) = answer
    else {
        return false;
    };
    let values: Vec<_> = reason.values.iter().map(Text::as_str).collect();
    reason.code == ReasonCode::PictureOfWrongShape && values == ["EnvironmentMapLight", "cube"]
}

fn light(diffuse: &str, specular: &str) -> String {
    format!("{LIGHT} {{ diffuse_map: \"{diffuse}\", specular_map: \"{specular}\" }}")
}

#[test]
fn light_from_the_sky_takes_only_six_sides() -> Outcome {
    let (_place, app) = with_pictures("#Camera")?;
    let agent = app.project.for_agent();
    let things = vec![ThingNumber(1)];
    for (diffuse, specular) in [
        ("sky.png", "six.ktx2"),
        ("six.ktx2", "sky.HDR"),
        ("flat.ktx2", "six.ktx2"),
    ] {
        let part = light(diffuse, specular);
        let add = SceneEdit::AddPart {
            things: things.clone(),
            part: part.as_str().into(),
        };
        let paste = SceneEdit::Paste {
            place: ThingPlace::LastIn(ThingHolder::Top),
            things: format!("#Room Children [ #Other {part} ]").into(),
        };
        for edit in [add, paste] {
            let asked = command(scene(), vec![edit]);
            assert!(is_refused(&app.ask(asked.clone())), "{part}");
            assert!(is_refused(&agent.ask(asked).wait()), "{part}");
        }
    }
    assert_eq!(app.text(), "#Camera");
    let add = |part: String| SceneEdit::AddPart {
        things: things.clone(),
        part: part.into(),
    };
    app.ask(command(scene(), vec![add(light("six.ktx2", "six.ktx2"))]))?;
    // The view says what is wrong with a file that nobody can read.
    app.ask(command(
        scene(),
        vec![SceneEdit::SetValue {
            things: things.clone(),
            part: LIGHT.into(),
            field: "diffuse_map".into(),
            value: "\"gone.ktx2\"".into(),
        }],
    ))?;
    let change = SceneEdit::SetValue {
        things,
        part: LIGHT.into(),
        field: "specular_map".into(),
        value: "\"sky.png\"".into(),
    };
    assert!(is_refused(&app.ask(command(scene(), vec![change]))));
    Ok(())
}

/// Other places take a flat picture.
#[test]
fn a_flat_picture_fits_elsewhere() -> Outcome {
    let (_place, app) = with_pictures("#Picture")?;
    let edit = SceneEdit::AddPart {
        things: vec![ThingNumber(1)],
        part: "bevy_sprite::sprite::Sprite { image: \"sky.png\" }".into(),
    };
    app.ask(command(scene(), vec![edit]))?;
    Ok(())
}
