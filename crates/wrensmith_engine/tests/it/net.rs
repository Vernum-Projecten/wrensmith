// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The net below the limits, with files that no limit knows.

use std::fs;
use std::io::{self, Write as _};
use std::thread;
use std::time::{Duration, Instant};

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext};
use bevy::image::Image;
use bevy::reflect::TypePath;
use bevy::tasks::block_on;
use image::{GrayImage, ImageFormat, Rgba, RgbaImage};
use wrensmith_link::app::{Gone, News};
use wrensmith_link::message::{Event, Reason, ReasonCode, Text};

use crate::ENGINE;
use crate::app_side::{
    LONG, Outcome, Running, is_green, is_red, let_in, middle, pointer, start, view,
};
use crate::ending::start_part;
use crate::project::{Project, TRANSFORM, deep_scene, flat_scene, scene, write_cube};

/// What the two readers below write when they have a file.
const BEGINS: &str = "a reader begins";

fn tell_that_it_begins() -> io::Result<()> {
    io::stderr().write_all(format!("{BEGINS}\n").as_bytes())
}

/// Waits until readers keep all four threads of Bevy for files.
fn wait_for_readers(running: &Running) -> Outcome {
    for _ in 0..4 {
        running.process.wait_for_line(BEGINS)?;
    }
    Ok(())
}

/// Never gets to the end of a file, and cannot be stopped.
#[derive(TypePath)]
pub(crate) struct Endless;

#[expect(
    clippy::unused_async_trait_impl,
    reason = "it keeps its thread, as a loader without an end does"
)]
impl AssetLoader for Endless {
    type Asset = Image;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        _: &mut dyn Reader,
        (): &(),
        _: &mut LoadContext<'_>,
    ) -> io::Result<Image> {
        tell_that_it_begins()?;
        loop {
            thread::sleep(Duration::from_secs(1));
        }
    }

    fn extensions(&self) -> &[&str] {
        &["stuck"]
    }
}

/// Is not done for a while, as a reader of large files on a slow computer.
#[derive(TypePath)]
pub(crate) struct Slow;

impl Slow {
    /// More than a file without an end gets.
    const TIME: Duration = Duration::from_secs(15);
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "it keeps its thread, as the loaders of Bevy do"
)]
impl AssetLoader for Slow {
    type Asset = Image;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        _: &mut dyn Reader,
        (): &(),
        _: &mut LoadContext<'_>,
    ) -> io::Result<Image> {
        tell_that_it_begins()?;
        thread::sleep(Self::TIME);
        Ok(Image::default())
    }

    fn extensions(&self) -> &[&str] {
        &["slow"]
    }
}

/// Takes ever more memory, up to 4 GiB, so the computer stays well when the net has a hole.
#[derive(TypePath)]
pub(crate) struct Hungry;

#[expect(
    clippy::unused_async_trait_impl,
    reason = "it works without a pause, as a loader does"
)]
impl AssetLoader for Hungry {
    type Asset = Image;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        _: &mut dyn Reader,
        (): &(),
        _: &mut LoadContext<'_>,
    ) -> io::Result<Image> {
        let mut all = Vec::new();
        for part in 0..400_u32 {
            all.push(vec![part.to_le_bytes()[0] | 1; 10 * 1024 * 1024]);
            thread::sleep(Duration::from_millis(5));
        }
        Err(io::Error::other(format!("{} parts", all.len())))
    }

    fn extensions(&self) -> &[&str] {
        &["hungry"]
    }
}

/// A project with a red cube in `assets/good.bsn`, and in `assets/a.bsn` the same with so many
/// pictures of this kind.
fn project(kind: &str, pictures: usize) -> Outcome<Project> {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    let cube = deep_scene(1)?;
    // It waits for a file that the other scene does not have.
    fs::copy(
        project.path("assets/models/cube.gltf"),
        project.path("assets/models/good.gltf"),
    )?;
    project.write("assets/good.bsn", cube.replace("cube.gltf", "good.gltf"))?;
    let mut text = cube.trim_end_matches(']').to_owned();
    for number in 0..pictures {
        let file = format!("{number}.{kind}");
        project.write(&format!("assets/{file}"), "text")?;
        let sprite = format!("bevy_sprite::sprite::Sprite {{ image: \"{file}\" }}");
        text = format!("{text} -- {sprite} {TRANSFORM}");
    }
    project.write("assets/a.bsn", format!("{text} ]"))?;
    Ok(project)
}

/// The app starts the next engine and opens everything again but the scene that is to blame.
fn starts_again(running: &Running) -> Outcome {
    let News::Gone { how, state } = running.hear_end()? else {
        return Err("no end".into());
    };
    assert_eq!(how, Gone::Lost, "a goodbye would mean that all is well");
    let suspects: Vec<_> = state.suspects().cloned().collect();
    assert_eq!(suspects, [scene("assets/a.bsn")]);
    let next = start(ENGINE)?;
    let size = next.engine.input(view(64, 64, 1.0));
    let opened = block_on(next.engine.open_again(&state, &suspects, LONG));
    let project = opened.project.ok_or("no project")?;
    next.explain("open the project again", project)?;
    let [(good, answer)] = opened.scenes.as_slice() else {
        return Err("only the other scene".into());
    };
    assert_eq!(*good, scene("assets/good.bsn"));
    next.explain("load the good scene again", answer.clone())?;
    next.wait_for_picture(size, |picture| is_red(middle(picture)))?;
    Ok(())
}

#[test]
fn a_file_without_an_end_is_told_and_the_rest_goes_on() -> Outcome {
    let project = project("stuck", 1)?;
    let running = let_in(start_part("never reads to the end", |_| {})?)?;
    let input = running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    running.wait_for_picture(input, |picture| is_red(middle(picture)))?;
    let Event::Problem { file, reason, .. } = running.hear_problem("is not done")? else {
        return Err("no problem".into());
    };
    assert_eq!(file, Some(scene("assets/0.stuck")));
    let slow = Reason::new(ReasonCode::FileTakesLong).with("10");
    assert_eq!(reason, Some(slow));
    running.load("assets/good.bsn")?;
    let input = running.engine.input(view(65, 65, 1.0));
    running.wait_for_picture(input, |picture| is_red(middle(picture)))?;
    Ok(())
}

#[test]
fn files_without_an_end_do_not_keep_the_next_scene_waiting() -> Outcome {
    let project = project("stuck", 6)?;
    let begins = Instant::now();
    let running = let_in(start_part("never reads to the end", |_| {})?)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    wait_for_readers(&running)?;
    // This tells how fast the computer is now.
    let usual = begins.elapsed();
    running.load("assets/good.bsn")?;
    let asked = Instant::now();
    let Event::Problem { file, reason, .. } = running.hear_problem("start again")? else {
        return Err("no problem".into());
    };
    let took = asked.elapsed();
    let limit = Duration::from_secs(40) + usual;
    assert!(took < limit, "it took {took:?} of {limit:?}");
    assert_eq!(file, Some(scene("assets/a.bsn")));
    let reason = reason.ok_or("a reason")?;
    assert_eq!(reason.code, ReasonCode::FileNeverEnds);
    assert!((1..=4).contains(&reason.values.len()), "{reason:?}");
    starts_again(&running)
}

/// A disk or a computer may be slow. Only a scene that waits for it is a reason to start again.
#[test]
fn slow_files_of_another_scene_do_not_end_the_engine() -> Outcome {
    let project = project("slow", 6)?;
    project.write("assets/small.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = let_in(start_part("never reads to the end", |_| {})?)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    wait_for_readers(&running)?;
    running.load("assets/small.bsn")?;
    let about_the_computer = [
        ReasonCode::DrawnByTheProcessor,
        ReasonCode::SpritesMisplaced,
    ]
    .map(|code| Some(Reason::new(code)));
    let until = Instant::now() + Slow::TIME;
    while Instant::now() < until {
        match running.news() {
            Some(News::Gone { state, .. }) => return Err(format!("it ended: {state:?}").into()),
            Some(News::Event(Event::Problem { text, reason, .. }))
                if !about_the_computer.contains(&reason) =>
            {
                return Err(text.as_str().into());
            }
            _ => thread::sleep(Duration::from_millis(20)),
        }
    }
    let input = running.engine.input(view(65, 65, 1.0));
    running.wait_for_picture(input, |picture| is_green(middle(picture)))?;
    Ok(())
}

/// Together they would take twice the limit, and more than one of them fits.
#[test]
#[cfg_attr(
    windows,
    ignore = "without a graphics card the pictures stay in the memory of the engine, so it ends (#147)"
)]
fn files_that_do_not_fit_in_memory_are_left_out() -> Outcome {
    const LIMIT: &str = "3000";
    const PICTURES: usize = 12;
    let project = project("png", 0)?;
    let mut picture = io::Cursor::new(Vec::new());
    GrayImage::new(8192, 8192).write_to(&mut picture, ImageFormat::Png)?;
    let mut text = deep_scene(1)?.trim_end_matches(']').to_owned();
    for number in 0..PICTURES {
        let file = format!("{number}.png");
        project.write(&format!("assets/{file}"), picture.get_ref())?;
        let sprite = format!("bevy_sprite::sprite::Sprite {{ image: \"{file}\" }}");
        text = format!("{text} -- {sprite} {TRANSFORM}");
    }
    project.write("assets/a.bsn", format!("{text} ]"))?;
    let running = let_in(start_part("never reads to the end", |engine| {
        engine.env("WRENSMITH_ENGINE_MEMORY", LIMIT);
    })?)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    let Event::Problem { file, reason, .. } = running.hear_problem("may not take so much")? else {
        return Err("no problem".into());
    };
    let file = file.ok_or("a file")?;
    assert!(file.as_str().contains("png"), "{file:?}");
    let reason = reason.ok_or("a reason")?;
    assert_eq!(reason.code, ReasonCode::NoMemoryForFile);
    running.load("assets/good.bsn")?;
    let input = running.engine.input(view(65, 65, 1.0));
    running.wait_for_picture(input, |picture| is_red(middle(picture)))?;
    Ok(())
}

/// A `.glb` file with so many pictures of this kind inside.
fn model_with(picture: &[u8], pictures: usize) -> Vec<u8> {
    let list = |one: &dyn Fn(usize) -> String| {
        let all: Vec<String> = (0..pictures).map(one).collect();
        all.join(",")
    };
    let size = picture.len();
    let mut text = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{}}],
        "materials":[{}],"textures":[{}],"images":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,
        list(&|at| format!(
            r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{at}}}}}}}"#
        )),
        list(&|at| format!(r#"{{"source":{at}}}"#)),
        list(&|at| format!(r#"{{"bufferView":{at},"mimeType":"image/png"}}"#)),
        list(&|at| format!(
            r#"{{"buffer":0,"byteOffset":{},"byteLength":{size}}}"#,
            at * size
        )),
        pictures * size
    )
    .into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut data = picture.repeat(pictures);
    data.resize(data.len().next_multiple_of(4), 0);
    let number = |length: usize| u32::try_from(length).unwrap_or(u32::MAX).to_le_bytes();
    let all = number(12 + 8 + text.len() + 8 + data.len());
    let parts: [&[u8]; 9] = [
        b"glTF",
        &2_u32.to_le_bytes(),
        &all,
        &number(text.len()),
        b"JSON",
        &text,
        &number(data.len()),
        b"BIN\0",
        &data,
    ];
    parts.concat()
}

/// The reader of models holds the file three times, and that counts when its pictures pack badly.
#[test]
fn a_model_that_packs_badly_does_not_end_the_engine() -> Outcome {
    let project = project("none", 0)?;
    let mut seed = 7_u32;
    let noise = RgbaImage::from_fn(2048, 2048, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        Rgba(seed.to_le_bytes())
    });
    let mut picture = io::Cursor::new(Vec::new());
    noise.write_to(&mut picture, ImageFormat::Png)?;
    project.write("assets/m.glb", model_with(picture.get_ref(), 31))?;
    let model = "bevy_world_serialization::components::WorldAssetRoot(\"m.glb#Scene0\")";
    project.write("assets/a.bsn", format!("#A {TRANSFORM} {model}"))?;
    let running = let_in(start_part("never reads to the end", |engine| {
        engine.env("WRENSMITH_ENGINE_MEMORY", "3000");
    })?)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    let Event::Problem { file, .. } = running.hear_problem("may not take so much")? else {
        return Err("no problem".into());
    };
    assert_eq!(file, Some(scene("assets/m.glb")));
    running.load("assets/good.bsn")?;
    let input = running.engine.input(view(65, 65, 1.0));
    running.wait_for_picture(input, |picture| is_red(middle(picture)))?;
    Ok(())
}

/// Bevy keeps the model for the second scene, and does not try its picture again.
#[test]
fn the_next_scene_with_the_same_model_tells_what_it_lacks() -> Outcome {
    let project = project("none", 0)?;
    let model = fs::read_to_string(project.path("assets/models/cube.gltf"))?;
    let texture = r#""baseColorTexture": { "index": 0 }, "metallicFactor""#;
    let model = model.replace(r#""metallicFactor""#, texture);
    let lists = r#""images": [{ "uri": "no.png" }], "textures": [{ "source": 0 }], "accessors""#;
    let model = model.replace(r#""accessors""#, lists);
    project.write("assets/models/cube.gltf", model)?;
    project.write("assets/b.bsn", deep_scene(1)?)?;
    let running = let_in(start_part("never reads to the end", |_| {})?)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    for scene_of in [
        "assets/a.bsn",
        "assets/b.bsn",
        "assets/a.bsn",
        "assets/a.bsn",
    ] {
        running.load(scene_of)?;
        let Event::Problem { file, .. } = running.hear_problem("it is not there")? else {
            return Err("no problem".into());
        };
        assert_eq!(file, Some(scene("assets/models/no.png")), "{scene_of}");
    }
    Ok(())
}

#[test]
fn the_engine_ends_before_it_takes_all_memory() -> Outcome {
    // Drawing without a graphics card takes more than 1000 on Windows.
    const LIMIT: &str = "3000";
    let project = project("hungry", 1)?;
    let running = let_in(start_part("is hungry", |engine| {
        engine.env("WRENSMITH_ENGINE_MEMORY", LIMIT);
    })?)?;
    let input = running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/good.bsn")?;
    running.wait_for_picture(input, |picture| is_red(middle(picture)))?;
    running.load("assets/a.bsn")?;
    let Event::Problem { file, reason, .. } = running.hear_problem("memory of this computer")?
    else {
        return Err("no problem".into());
    };
    assert_eq!(file, Some(scene("assets/a.bsn")));
    let reason = reason.ok_or("a reason")?;
    assert_eq!(reason.code, ReasonCode::MemoryFull);
    let mut values: Vec<&str> = reason.values.iter().map(Text::as_str).collect();
    // On a slow disk the cube of this scene can still be read beside it.
    values.retain(|value| !value.starts_with("assets/models/cube."));
    assert_eq!(values, [LIMIT, "assets/0.hungry"]);
    starts_again(&running)
}

#[test]
fn the_scene_that_the_graphics_card_refuses_is_named() -> Outcome {
    names_the_refused_scene("asks too much of the card")
}

#[test]
fn a_panic_does_not_hide_what_the_graphics_card_refused() -> Outcome {
    names_the_refused_scene("asks too much of the card and panics")
}

fn names_the_refused_scene(part: &str) -> Outcome {
    let project = project("none", 0)?;
    let running = let_in(start_part(part, |_| {})?)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(&project)?;
    running.load("assets/good.bsn")?;
    running.load("assets/a.bsn")?;
    // The first pictures came long ago, so nothing but the name tells which scene it is.
    running.settle()?;
    running.engine.input(pointer(5.0, 5.0));
    let Event::Problem { file, reason, .. } = running.hear_problem("graphics card refused")? else {
        return Err("no problem".into());
    };
    assert_eq!(file, Some(scene("assets/a.bsn")));
    assert_eq!(reason, Some(Reason::new(ReasonCode::GraphicsFailed)));
    starts_again(&running)
}
