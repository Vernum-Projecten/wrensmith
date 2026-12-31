// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small files that ask for far more than the computer has, with the real process.

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, GrayImage, ImageEncoder as _, ImageFormat};
use wrensmith_link::app::News;
use wrensmith_link::message::{Event, PathInProject, Reason, ReasonCode};

use crate::ENGINE;
use crate::app_side::{Outcome, Running, is_green, is_red, middle, start, view};
use crate::project::{Project, deep_scene, flat_scene, place, write_cube};

/// Opens a project with a red cube and one more file, and shows both in one scene.
fn show(file: &str, content: &[u8], thing: &str) -> Outcome<(Project, Running)> {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    project.write(&format!("assets/{file}"), content)?;
    let cube = deep_scene(1)?;
    let scene = cube.trim_end_matches(']');
    // What is refused has a mark, which would cover the cube at the same place.
    let beside = place(1.6, 0.0, 0.0);
    project.write("assets/a.bsn", format!("{scene} -- {thing} {beside} ]"))?;
    project.write("assets/good.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    let input = running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    // The rest of the scene is there.
    running.wait_for_picture(input, |picture| is_red(middle(picture)))?;
    Ok((project, running))
}

fn refuses(file: &str, content: &[u8], thing: &str, expected: ReasonCode) -> Outcome {
    refuses_as(file, content, thing, |code| code == expected)
}

/// Waits for the problem with this file, and looks whether the engine works on.
fn refuses_as(
    file: &str,
    content: &[u8],
    thing: &str,
    is_right: impl Fn(ReasonCode) -> bool,
) -> Outcome {
    let (_project, running) = show(file, content, thing)?;
    let Event::Problem {
        file: told, reason, ..
    } = running.hear_problem("The view leaves this")?
    else {
        return Err("no problem".into());
    };
    assert_eq!(
        told,
        Some(PathInProject::try_from(format!("assets/{file}"))?)
    );
    let code = reason.ok_or("a reason")?.code;
    assert!(is_right(code), "{file}: {code:?}");
    running.load("assets/good.bsn")?;
    let input = running.engine.input(view(65, 65, 1.0));
    running.wait_for_picture(input, |picture| is_green(middle(picture)))?;
    Ok(())
}

const MODEL: &str = "bevy_world_serialization::components::WorldAssetRoot(\"a.gltf#Scene0\")";

/// Each of these parts holds the next one twice, so Bevy would make billions.
#[test]
fn a_model_whose_parts_double_is_refused() -> Outcome {
    let nodes: Vec<_> = (1..34)
        .map(|next| format!("{{\"children\":[{next},{next}]}}"))
        .collect();
    let model = format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{},{{}}]}}",
        nodes.join(",")
    );
    refuses(
        "a.gltf",
        model.as_bytes(),
        MODEL,
        ReasonCode::ModelTooManyParts,
    )
}

/// It would take 10 GB, from 600 bytes.
#[test]
fn a_model_that_counts_values_without_data_is_refused() -> Outcome {
    let model = r#"{"asset":{"version":"2.0"},"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "accessors":[{"componentType":5126,"count":900000000,"type":"VEC3",
            "min":[0,0,0],"max":[1,1,1],"sparse":{"count":1,
            "indices":{"bufferView":0,"componentType":5123},"values":{"bufferView":1}}}],
        "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":4},
            {"buffer":0,"byteOffset":4,"byteLength":12}],
        "buffers":[{"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAAAAAA==",
            "byteLength":16}]}"#;
    refuses("a.gltf", model.as_bytes(), MODEL, ReasonCode::ModelTooLarge)
}

fn sprite(file: &str) -> String {
    format!("bevy_sprite::sprite::Sprite {{ image: \"{file}\" }}")
}

#[test]
fn a_small_picture_that_unpacks_to_a_huge_one_is_refused() -> Outcome {
    let mut png = Vec::new();
    GrayImage::new(1, 1).write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)?;
    // Both sides stand at the start, and the sum behind them is only looked at later.
    png[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    refuses("a.png", &png, &sprite("a.png"), ReasonCode::PictureTooLong)?;
    let hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 16000 +X 16000\n";
    // Each side of this one fits most graphics cards, and it takes 4 GB.
    refuses_as("a.hdr", hdr, &sprite("a.hdr"), |code| {
        [ReasonCode::PictureTooLarge, ReasonCode::PictureTooLong].contains(&code)
    })
}

#[test]
fn a_large_picture_still_loads() -> Outcome {
    let side = 8192_u32;
    let picture = GrayImage::from_pixel(side, side, [200].into());
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::NoFilter)
        .write_image(&picture, side, side, ExtendedColorType::L8)?;
    let project = Project::new()?;
    project.write("assets/a.png", png)?;
    let scene = flat_scene([0.0, 0.8, 0.0]);
    let scene = scene.replace("custom_size:", "image: \"a.png\", custom_size:");
    project.write("assets/a.bsn", scene)?;
    let running = start(ENGINE)?;
    let input = running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    running.wait_for_picture(input, |picture| is_green(middle(picture)))?;
    running.settle()?;
    for news in running.all_news()? {
        // Without a graphics card the engine tells that, and names no file. On a slow computer it
        // also tells that this one takes long.
        let News::Event(Event::Problem {
            file: Some(_),
            reason,
            ..
        }) = &news
        else {
            continue;
        };
        let code = reason.as_ref().map(|reason| reason.code);
        assert_eq!(code, Some(ReasonCode::FileTakesLong), "{news:?}");
    }
    Ok(())
}

const LIGHT: &str = "bevy_light::probe::LightProbe";

/// The graphics card refused to draw with these, and the engine ended.
#[test]
fn a_flat_picture_is_no_light_from_all_sides() -> Outcome {
    let mut png = Vec::new();
    GrayImage::new(4, 4).write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)?;
    let map = "bevy_light::probe::EnvironmentMapLight {
        diffuse_map: \"a.png\", specular_map: \"a.png\", intensity: 1.0 }";
    let volume = "bevy_light::probe::IrradianceVolume { voxels: \"a.png\", intensity: 1.0 }";
    let made = "bevy_light::probe::GeneratedEnvironmentMapLight {
        environment_map: \"a.png\", intensity: 1.0 }";
    for thing in [map, volume, made] {
        let expected = ReasonCode::PictureOfWrongShape;
        refuses("a.png", &png, &format!("{LIGHT} {thing}"), expected)?;
    }
    Ok(())
}

#[test]
fn letters_have_a_largest_size() -> Outcome {
    let size = "bevy_text::text::FontSize";
    for size in [
        format!("{size}::Px(30000.0)"),
        format!("{size}::Vw(90000.0)"),
    ] {
        let text = format!(
            "bevy_sprite::text2d::Text2d(\"Hello\")
            bevy_text::text::TextFont {{ font_size: {size} }}"
        );
        let (_project, running) = show("a.txt", b"", &text)?;
        let problem = running.hear_problem("letters of a text")?;
        let Event::Problem { file, reason, .. } = problem else {
            return Err("no problem".into());
        };
        assert_eq!(
            file,
            Some(PathInProject::try_from("assets/a.bsn".to_owned())?)
        );
        let reason = reason.ok_or("a reason")?;
        assert_eq!(reason, Reason::new(ReasonCode::TextTooLarge).with("1024"));
        // Two screens in one: the same letters have twice the points.
        let input = running.engine.input(view(128, 128, 16.0));
        running.wait_for_picture(input, |_| true)?;
        running.settle()?;
        let news = running.all_news()?;
        assert!(!news.iter().any(|news| matches!(news, News::Gone { .. })));
    }
    Ok(())
}
