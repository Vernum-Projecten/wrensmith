// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small pictures of the files of a project, from the real engine.

use std::env;
use std::fs;
use std::path::Path;

use image::{Rgb, RgbImage, RgbaImage};
use wrensmith_link::app::AskError;
use wrensmith_link::message::{DrawSmallPicture, ReasonCode, Refusal, SmallPicture};

use crate::ENGINE;
use crate::app_side::{LONG, Outcome, Running, is_red, start};
use crate::project::{Project, scene, write_cube};

const SIDE: u32 = 112;
const MIDDLE: u32 = 56;

/// The simple shapes of our own, from a cube to stairs.
const SHAPES: &str = include_str!("../../../wrensmith_project/src/shapes.gltf");

fn ask(running: &Running, file: &str) -> Result<SmallPicture, AskError> {
    running.ask(DrawSmallPicture {
        file: scene(file),
        side: SIDE,
    })
}

/// Makes one, and saves it where `WRENSMITH_PICTURES` says.
fn draw(running: &Running, file: &str) -> Outcome<RgbaImage> {
    let made = running.explain(file, ask(running, file))?;
    let png = made.png.into_bytes();
    if let Some(folder) = env::var_os("WRENSMITH_PICTURES") {
        fs::create_dir_all(&folder)?;
        let name = Path::new(file).file_name().ok_or("a name")?;
        fs::write(
            Path::new(&folder).join(name).with_added_extension("png"),
            &png,
        )?;
    }
    Ok(image::load_from_memory(&png)?.into_rgba8())
}

/// Returns why there is none.
fn refused(running: &Running, file: &str) -> Outcome<ReasonCode> {
    match ask(running, file) {
        Err(AskError::Refused(Refusal::NoPicture { reason, .. })) => {
            Ok(reason.ok_or("a reason")?.code)
        }
        other => Err(format!("{file}: {other:?}").into()),
    }
}

/// Returns how many pixels show something.
fn covered(picture: &RgbaImage) -> usize {
    picture.pixels().filter(|pixel| pixel.0[3] > 0).count()
}

/// Writes the cube with another node, so that it has another size or stands elsewhere.
fn write_as(project: &Project, name: &str, node: &str) -> Outcome {
    let cube = fs::read_to_string(project.path("assets/models/cube.gltf"))?;
    let other = cube.replace(r#"{ "mesh": 0 }"#, &format!(r#"{{ "mesh": 0, {node} }}"#));
    assert_ne!(cube, other);
    project.write(&format!("assets/models/{name}.gltf"), other)?;
    Ok(())
}

/// However large a model is and wherever it stands, it fills its picture.
#[test]
fn a_model_of_any_size_at_any_place_fills_its_picture() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    for (name, node) in [
        ("huge", r#""scale": [90000, 90000, 90000]"#),
        ("tiny", r#""scale": [0.0001, 0.0001, 0.0001]"#),
        ("shifted", r#""translation": [5000, -300, 800]"#),
        ("rod", r#""scale": [0.01, 3, 0.01]"#),
    ] {
        write_as(&project, name, node)?;
    }
    let running = start(ENGINE)?;
    running.open(&project)?;
    let cube = draw(&running, "assets/models/cube.gltf")?;
    assert_eq!(cube.dimensions(), (SIDE, SIDE));
    let [red, green, blue, strength] = cube.get_pixel(MIDDLE, MIDDLE).0;
    assert!(is_red([red, green, blue]) && strength == 255);
    assert_eq!(cube.get_pixel(0, 0).0[3], 0, "nothing is behind it");
    let usual = covered(&cube);
    assert!(usual > 3000, "{usual}");
    for name in ["huge", "tiny", "shifted"] {
        let other = covered(&draw(&running, &format!("assets/models/{name}.gltf"))?);
        assert!(
            other.abs_diff(usual) * 20 < usual,
            "{name}: {other} and not {usual}"
        );
    }
    let rod = covered(&draw(&running, "assets/models/rod.gltf")?);
    assert!((8..800).contains(&rod), "{rod}");
    Ok(())
}

/// Nobody gets an empty picture, and each reason is the true one.
#[test]
fn a_file_without_a_picture_says_why() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    write_as(&project, "flat", r#""scale": [0, 0, 0]"#)?;
    let cube = fs::read_to_string(project.path("assets/models/cube.gltf"))?;
    project.write(
        "assets/models/empty.gltf",
        cube.replace(r#""nodes": [0]"#, r#""nodes": []"#),
    )?;
    project.write("assets/models/broken.gltf", cube.replace(']', ""))?;
    project.write(
        "assets/models/alone.gltf",
        cube.replace("cube.bin", "gone.bin"),
    )?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    for (file, why) in [
        ("models/flat.gltf", ReasonCode::NothingToSee),
        ("models/empty.gltf", ReasonCode::NothingToSee),
        ("models/broken.gltf", ReasonCode::FileBroken),
        ("models/alone.gltf", ReasonCode::FileBroken),
        ("models/none.gltf", ReasonCode::FileMissing),
    ] {
        assert_eq!(refused(&running, &format!("assets/{file}"))?, why, "{file}");
    }
    // The engine goes on after each of them.
    assert!(covered(&draw(&running, "assets/models/cube.gltf")?) > 3000);
    Ok(())
}

/// Returns a cube with the texture `paint.png` beside it.
fn painted() -> Outcome<String> {
    // Only a shape that says where its texture lies shows one.
    let mut cube: serde_json::Value = serde_json::from_str(SHAPES)?;
    let parts = cube.as_object_mut().ok_or("a model")?;
    parts.insert("scenes".into(), serde_json::json!([{ "nodes": [0] }]));
    parts.insert("textures".into(), serde_json::json!([{ "source": 0 }]));
    parts.insert("images".into(), serde_json::json!([{ "uri": "paint.png" }]));
    let paint = serde_json::json!({ "baseColorTexture": { "index": 0 } });
    parts.insert(
        "materials".into(),
        serde_json::json!([{ "pbrMetallicRoughness": paint }]),
    );
    Ok(cube.to_string())
}

/// A model whose texture is missing shows its shape, and the app hears of every file that belongs to it.
#[test]
fn a_model_shows_without_its_texture_and_again_when_it_is_there() -> Outcome {
    let project = Project::new()?;
    project.write("assets/models/painted.gltf", painted()?)?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    let file = "assets/models/painted.gltf";
    assert!(covered(&draw(&running, file)?) > 3000);
    let mut files = running.explain(file, ask(&running, file))?.files;
    files.sort();
    let all = ["assets/models/paint.png", "assets/models/painted.gltf"];
    assert_eq!(files, all.map(scene));
    RgbImage::from_pixel(4, 4, Rgb([220, 0, 0])).save(project.path("assets/models/paint.png"))?;
    // Nothing of the time before comes back.
    let red = draw(&running, file)?;
    let [red, green, blue, _] = red.get_pixel(MIDDLE, MIDDLE).0;
    assert!(is_red([red, green, blue]), "{red} {green} {blue}");
    Ok(())
}

/// Models of one kit often share a texture. Each says so, and none shows the colour from before.
#[test]
fn two_models_with_one_texture_both_name_it() -> Outcome {
    let project = Project::new()?;
    let paint = |colour| {
        let picture = RgbImage::from_pixel(4, 4, Rgb(colour));
        picture.save(project.path("assets/models/paint.png"))
    };
    for name in ["one", "two"] {
        project.write(&format!("assets/models/{name}.gltf"), painted()?)?;
    }
    paint([0, 0, 220])?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    // Both wait at once, so the second begins right behind the first.
    let asked = ["one", "two", "one"].map(|name| {
        let question = DrawSmallPicture {
            file: scene(&format!("assets/models/{name}.gltf")),
            side: SIDE,
        };
        running.engine.ask(question, LONG)
    });
    for asked in asked {
        let made = running.explain("a model of the kit", asked.wait())?;
        let paint = scene("assets/models/paint.png");
        assert!(made.files.contains(&paint), "{:?}", made.files);
    }
    paint([220, 0, 0])?;
    let two = draw(&running, "assets/models/two.gltf")?;
    let [red, green, blue, _] = two.get_pixel(MIDDLE, MIDDLE).0;
    assert!(is_red([red, green, blue]), "{red} {green} {blue}");
    Ok(())
}

#[test]
fn a_picture_gets_smaller_and_keeps_its_form() -> Outcome {
    let project = Project::new()?;
    RgbImage::from_fn(1000, 500, |x, _| {
        if x < 500 {
            Rgb([200, 0, 0])
        } else {
            Rgb([0, 0, 200])
        }
    })
    .save(project.path("assets/wide.png"))?;
    RgbImage::from_pixel(20, 30, Rgb([0, 200, 0])).save(project.path("assets/little.jpg"))?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    let wide = draw(&running, "assets/wide.png")?;
    assert_eq!(wide.dimensions(), (112, 56));
    assert_eq!(wide.get_pixel(20, 20).0, [200, 0, 0, 255]);
    assert_eq!(draw(&running, "assets/little.jpg")?.dimensions(), (20, 30));
    Ok(())
}

/// A flat shape can have one side only. This one is seen from behind alone.
#[test]
fn a_shape_with_one_side_is_seen_from_that_side() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    let cube = fs::read_to_string(project.path("assets/models/cube.gltf"))?;
    // The fourth and the sixth side of the cube look to the back. Each has six corners of two bytes.
    let back = cube.replace(r#""count": 36"#, r#""byteOffset": 60, "count": 6"#);
    assert_ne!(cube, back);
    project.write("assets/models/back.gltf", back)?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    assert!(covered(&draw(&running, "assets/models/back.gltf")?) > 1000);
    Ok(())
}

/// Draws the pictures of our own shapes, which come with the app.
///
/// ```text
/// cargo test -p wrensmith_engine --test it -- --ignored small::the_shapes_of_the_app
/// ```
#[test]
#[ignore = "it writes files of this repository"]
fn the_shapes_of_the_app() -> Outcome {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let to = crates.join("wrensmith/shapes");
    fs::create_dir_all(&to)?;
    let project = Project::new()?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    let names = [
        "cube", "ball", "capsule", "cylinder", "cone", "ring", "floor", "stairs",
    ];
    for (number, name) in names.into_iter().enumerate() {
        let mut one: serde_json::Value = serde_json::from_str(SHAPES)?;
        *one.pointer_mut("/scenes/0/nodes").ok_or("a scene")? = serde_json::json!([number]);
        let file = format!("assets/{name}.gltf");
        project.write(&file, one.to_string())?;
        let made = running.explain(&file, ask(&running, &file))?;
        fs::write(to.join(format!("{name}.png")), made.png.into_bytes())?;
    }
    Ok(())
}
