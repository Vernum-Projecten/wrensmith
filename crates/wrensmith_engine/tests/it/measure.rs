// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures the real engine, and saves the pictures that it makes.
//!
//! ```text
//! WRENSMITH_PICTURES=<folder> cargo test --release -p wrensmith_engine --test it -- \
//!     --ignored --nocapture measure::
//! ```
//!
//! The numbers belong to the computer, so it judges only two of the same computer.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use wrensmith_link::app::{News, Picture};
use wrensmith_link::message::{
    Button, CameraMove, CameraStand, End, Event, HandleTool, Input, Key, Modifiers, NamedKey,
    OpenProject, PathInProject, Position, ProjectFolder, SelectHow, SelectWhat, ThingNumber, Undo,
    UnsavedEdits, ViewChange,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

use crate::ENGINE;
use crate::app_side::{
    LONG, Outcome, Process, Running, is_red, let_in, middle, pointer, press, start, view,
};
use crate::project::{Project, deep_scene, flat_scene, scene, write_cube};

const SIZES: [(u32, u32); 2] = [(1280, 800), (3200, 2000)];

/// The most time that `dxcompiler.dll` may take to the first whole picture, as a part of the time of the
/// compiler of Windows on the same computer. On 31 December 2026 it took 0.33 to 0.51 on those of GitHub.
/// No specification governs this: our own design.
const MOST_OF_FXC: f64 = 0.75;

#[test]
#[ignore = "it takes minutes and has nothing to fail for"]
fn the_engine_on_this_computer() -> Outcome {
    let folder = env::var_os("WRENSMITH_PICTURES").ok_or("where do the pictures go?")?;
    let folder = Path::new(&folder);
    fs::create_dir_all(folder)?;
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.3, 0.1])?;
    project.write("assets/deep.bsn", deep_scene(400)?)?;
    project.write("assets/many.bsn", deep_scene(5000)?)?;
    project.write("assets/flat.bsn", flat_scene([0.1, 0.7, 0.3]))?;
    first_pictures(&project)?;
    let running = start(ENGINE)?;
    running.open(&project)?;
    for (width, height) in SIZES {
        for scene in ["deep", "many"] {
            running.engine.input(view(width, height, 2.0));
            running.load(&format!("assets/{scene}.bsn"))?;
            save(
                &running,
                &folder.join(format!("{scene}-{width}x{height}.png")),
            )?;
            println!("\n{scene}, {width} by {height}");
            measure(&running)?;
        }
    }
    running.engine.input(view(640, 400, 1.0));
    running.load("assets/flat.bsn")?;
    save(&running, &folder.join("flat-640x400.png"))?;
    running.engine.ask(End {}, LONG).wait()?;
    Ok(())
}

/// The tools of the view with 5,000 things (Q-6).
///
/// It prints how many pictures came each second while the pointer moved 120 times a second.
#[test]
#[ignore = "it has nothing to fail for"]
fn the_tools_with_5000_things() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.3, 0.1])?;
    project.write("assets/a.bsn", deep_scene(5000)?)?;
    let running = start(ENGINE)?;
    running.engine.input(view(2560, 1600, 2.0));
    running.open(&project)?;
    running.load("assets/a.bsn")?;
    running.settle()?;
    let button = |button, down| Input::Button { button, down };
    let drag = |what: &str, with, from: (f32, f32)| -> Outcome {
        running.engine.input(pointer(from.0, from.1));
        running.settle()?;
        running.engine.input(button(with, true));
        let mut number = 0.0_f32;
        let mut pictures = 0.0_f64;
        let used = processor(&running, Duration::from_secs(5), |running| {
            number += 1.0;
            // Back and forth, so that the scene stays in the view.
            let way = 150.0 * (number / 60.0).sin();
            running.engine.input(pointer(from.0 + way, from.1));
            let next = Instant::now() + Duration::from_micros(8_333);
            while Instant::now() < next {
                pictures += f64::from(running.engine.picture().is_some());
                thread::sleep(Duration::from_micros(500));
            }
        });
        running.engine.input(button(with, false));
        running.settle()?;
        println!("  {what}: {:.0} pictures a second, {used}", pictures / 5.0);
        Ok(())
    };
    println!("5000 things, 2560 by 1600");
    let alt = |alt| Input::Modifiers {
        down: Modifiers {
            alt,
            ..Modifiers::default()
        },
    };
    running.engine.input(alt(true));
    drag("turning around", Button::Left, (1280.0, 800.0))?;
    running.engine.input(alt(false));
    drag("sliding", Button::Middle, (1280.0, 800.0))?;
    let still = processor(&running, Duration::from_secs(5), |_| {});
    println!("  still: {still}");
    let began = Instant::now();
    let all = running.select(SelectWhat::All, SelectHow::Only)?;
    println!("  selecting all {}: {:.1?}", all.len(), began.elapsed());
    running.engine.input(alt(true));
    drag(
        "turning around, all selected",
        Button::Left,
        (1280.0, 800.0),
    )?;
    running.engine.input(alt(false));
    let still = processor(&running, Duration::from_secs(5), |_| {});
    println!("  still, all selected: {still}");
    running.change(vec![ViewChange::Tool(HandleTool::Move)])?;
    // The camera turned, and the arrow of X has to go to the right.
    let place = |x, y, z| Position::new(x, y, z).ok_or("a place");
    running.look(CameraMove::Stand(CameraStand {
        at: place(0.0, 90.0, 90.0)?,
        target: place(0.0, 0.0, 0.0)?,
    }))?;
    // The list, the camera and the sun of the scene come first. The camera stands far from the
    // cubes, and then the handles are not in the middle of the view.
    let cubes: Vec<ThingNumber> = all.into_iter().filter(|thing| thing.0 > 4).collect();
    // Rows from the middle, so that their own middle is in the view.
    let some = |count: usize| cubes[(5000 - count).div_euclid(2)..][..count].to_vec();
    for (what, things) in [("one", some(1)), ("1000", some(1000)), ("5000", some(5000))] {
        running.select(SelectWhat::Things(things), SelectHow::Only)?;
        running.look(CameraMove::Selection)?;
        running.settle()?;
        // The arrow of X goes to the right from the middle, where the selection is.
        drag(&format!("moving {what}"), Button::Left, (1390.0, 800.0))?;
        let scene = scene("assets/a.bsn");
        let began = Instant::now();
        let undone = running.ask(Undo { scene })?;
        assert!(undone.step.is_some(), "the drag missed the handle");
        println!("  taking it back: {:.1?}", began.elapsed());
    }
    Ok(())
}

/// Saves a picture of each scene in the `assets` of a project, to compare two engines.
///
/// `WRENSMITH_SCENES` is the project, and `WRENSMITH_PICTURES` the folder for the pictures. What
/// the engine says about a scene comes beside its picture.
#[test]
#[ignore = "it needs a project and has nothing to fail for"]
fn a_picture_of_each_scene() -> Outcome {
    let project = env::var_os("WRENSMITH_SCENES").ok_or("which project?")?;
    let project = ProjectRoot::open(Path::new(&project))?;
    let folder = env::var_os("WRENSMITH_PICTURES").ok_or("where do the pictures go?")?;
    let folder = Path::new(&folder);
    fs::create_dir_all(folder)?;
    let mut scenes = Vec::new();
    for file in fs::read_dir(project.folder().join("assets"))? {
        let file = file?.path();
        if file.extension().is_some_and(|ending| ending == "bsn") {
            scenes.extend(file.file_stem().map(|name| name.display().to_string()));
        }
    }
    scenes.sort();
    let running = start(ENGINE)?;
    let mark = FolderMark::of(project.folder(), false).ok_or("a folder without a mark")?;
    let project_folder = ProjectFolder::new(project.folder(), mark)?;
    let question = OpenProject {
        unsaved: UnsavedEdits::Keep,
        folder: project_folder,
    };
    running.engine.ask(question, LONG).wait()?;
    running.engine.input(view(640, 400, 1.0));
    for scene in scenes {
        let began = Instant::now();
        let mut words = String::new();
        if let Err(error) = running.load(&format!("assets/{scene}.bsn")) {
            writeln!(words, "{error}")?;
        }
        let opened = began.elapsed();
        save(&running, &folder.join(format!("{scene}.png")))?;
        println!(
            "{scene}: open after {opened:.1?}, at rest after {:.1?}",
            began.elapsed()
        );
        while let Some(news) = running.news() {
            if let News::Event(Event::Problem { file, text, .. }) = news {
                let file = file.as_ref().map_or("", PathInProject::as_str);
                writeln!(words, "{file}: {}", text.as_str())?;
            }
        }
        fs::write(folder.join(format!("{scene}.txt")), words)?;
    }
    Ok(())
}

/// From the start of the process to a whole picture of a scene. The checks print it on each system. With
/// our compiler for DirectX 12 it also has to be faster than with the one of Windows.
#[test]
#[ignore = "its time belongs to the computers of the checks"]
fn the_first_whole_picture() -> Outcome {
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.05, 0.05])?;
    project.write("assets/deep.bsn", deep_scene(9)?)?;
    let (ours, line) = faster_start(&project, None)?;
    if let Ok(wanted) = env::var("WRENSMITH_COMPILER") {
        // Without this, a file that is not used would only be missing from the comparison.
        assert!(line.contains(&format!("compiler=\"{wanted}\"")), "{line}");
    }
    if line.contains("compiler=\"dxcompiler.dll\"") {
        let (windows, line) = faster_start(&project, Some("fxc"))?;
        assert!(line.contains("compiler=\"FXC\""), "{line}");
        let part = ours.as_secs_f64() / windows.as_secs_f64();
        println!("dxcompiler.dll takes {part:.2} of the time of FXC");
        assert!(part < MOST_OF_FXC, "{ours:.1?} is too long: {windows:.1?}");
    }
    Ok(())
}

/// Returns the time to the whole picture for the faster of two starts, and what the engine draws with.
fn faster_start(project: &Project, compiler: Option<&str>) -> Outcome<(Duration, String)> {
    let mut fastest = (Duration::MAX, String::new());
    for number in 1..=2 {
        let began = Instant::now();
        let running = let_in(Process::start(ENGINE, |engine| {
            if let Some(compiler) = compiler {
                engine.env("WGPU_DX12_COMPILER", compiler);
            }
        })?)?;
        let size = running.engine.input(view(320, 200, 1.0));
        running.open(project)?;
        running.load("assets/deep.bsn")?;
        running.wait_for_picture(size, |picture| is_red(middle(picture)))?;
        let scene = began.elapsed();
        let whole = last_picture(&running).duration_since(began);
        println!("start {number}: the scene after {scene:.1?}, whole after {whole:.1?}");
        let line = running
            .process
            .wait_for_line("the engine draws with this")?;
        println!("  {}", line.trim());
        if whole < fastest.0 {
            fastest = (whole, line);
        }
    }
    Ok(fastest)
}

/// Measures from the start of the process, ten times.
fn first_pictures(project: &Project) -> Outcome {
    let (mut joined, mut empty, mut scene) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..10 {
        let began = Instant::now();
        let running = start(ENGINE)?;
        joined.push(began.elapsed());
        let first = running.engine.input(view(1280, 800, 2.0));
        running.wait_for_picture(first, |_| true)?;
        empty.push(began.elapsed());
        running.open(project)?;
        running.load("assets/deep.bsn")?;
        running.wait_for_picture(first, |picture| red_parts(picture) > 1000)?;
        scene.push(began.elapsed());
    }
    println!("from the start of the process, the middle one and the slowest of 10");
    println!("  the engine is in       {}", spread(&mut joined));
    println!("  an empty picture       {}", spread(&mut empty));
    println!("  a picture of the scene {}", spread(&mut scene));
    Ok(())
}

fn red_parts(picture: &Picture) -> usize {
    let is_red = |pixel: &&[u8]| matches!(pixel, [blue, _, red, _] if *red > 60 && *blue < red / 2);
    picture.pixels().chunks(4).filter(is_red).count()
}

fn measure(running: &Running) -> Outcome {
    running.settle()?;
    let still = processor(running, Duration::from_secs(5), |_| {});
    println!("  processor, still       {still}");
    let mut times = Vec::new();
    for number in 0..200_u8 {
        let sent = Instant::now();
        let input = running.engine.input(press(number % 2 == 0));
        running.wait_for_picture(input, |_| true)?;
        times.push(sent.elapsed());
        thread::sleep(Duration::from_millis(20));
    }
    println!("  input to picture       {}", spread(&mut times));
    // Sixty inputs a second, each of which asks for a picture.
    let mut pictures = 0.0_f64;
    let moving = processor(running, Duration::from_secs(5), |running| {
        let key = Key::Named(NamedKey::Space);
        let again = true;
        running.engine.input(Input::Key {
            key,
            down: true,
            again,
        });
        let next = Instant::now() + Duration::from_micros(16_667);
        while Instant::now() < next {
            pictures += f64::from(running.engine.picture().is_some());
            thread::sleep(Duration::from_micros(500));
        }
    });
    println!(
        "  processor, moving      {moving}, {:.0} pictures a second",
        pictures / 5.0
    );
    println!("  memory                 {}", ps(running, "rss=")?);
    Ok(())
}

/// Returns how much of one core the engine uses during this time.
fn processor(running: &Running, during: Duration, mut each: impl FnMut(&Running)) -> String {
    let used = || ps(running, "time=").map_or(f64::NAN, |time| seconds(&time));
    let (before, start) = (used(), Instant::now());
    while start.elapsed() < during {
        each(running);
        thread::sleep(Duration::from_millis(1));
    }
    let share = (used() - before) / start.elapsed().as_secs_f64() * 100.0;
    format!("{share:.1}% of one core")
}

/// Asks the system about the process of the engine. Windows has no `ps`.
#[expect(clippy::disallowed_types, reason = "a measurement asks the system")]
pub(crate) fn ps(running: &Running, what: &str) -> Outcome<String> {
    let id = running.process.child.borrow().id().to_string();
    let answer = std::process::Command::new("ps")
        .args(["-o", what, "-p", &id])
        .output()?;
    Ok(String::from_utf8(answer.stdout)?.trim().to_owned())
}

/// Reads a time such as `1:02.34`.
fn seconds(time: &str) -> f64 {
    time.split(':')
        .filter_map(|part| part.parse::<f64>().ok())
        .fold(0.0, |all, part| all * 60.0 + part)
}

pub(crate) fn spread(times: &mut [Duration]) -> String {
    times.sort_unstable();
    let at = |share: usize| times.get((times.len() * share).div_ceil(100).max(1) - 1);
    format!(
        "{:.1?}, {:.1?} for the slowest 5%, {:.1?} at most",
        at(50).copied().unwrap_or_default(),
        at(95).copied().unwrap_or_default(),
        times.last().copied().unwrap_or_default()
    )
}

/// Returns when the last picture came. None for half a second is enough for a measurement, and a
/// test waits with `settle`.
fn last_picture(running: &Running) -> Instant {
    let (start, mut last) = (Instant::now(), Instant::now());
    while last.elapsed() < Duration::from_millis(500) && start.elapsed() < LONG {
        if running.engine.picture().is_some() || running.is_preparing() {
            last = Instant::now();
        }
        thread::sleep(Duration::from_millis(1));
    }
    last
}

/// Saves the picture when nothing changes any more.
pub(crate) fn save(running: &Running, file: &Path) -> Outcome {
    let picture = running.settle()?;
    let size = Extent3d {
        width: picture.size().width(),
        height: picture.size().height(),
        depth_or_array_layers: 1,
    };
    let format = TextureFormat::Bgra8UnormSrgb;
    let usage = RenderAssetUsages::default();
    let dimension = TextureDimension::D2;
    let image = Image::new(size, dimension, picture.into_pixels(), format, usage);
    image.try_into_dynamic()?.save(file)?;
    Ok(())
}
