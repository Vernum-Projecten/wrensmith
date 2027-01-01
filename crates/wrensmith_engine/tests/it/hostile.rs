// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Projects whose files would harm the engine, with the real process.

use std::fmt::Write as _;
use std::fs::File;
use std::ops::Deref;
use std::time::{Duration, Instant};

use wrensmith_link::app::{AskError, News};
use wrensmith_link::message::{Event, Reason, ReasonCode, Refusal, ShowScene};

use crate::ENGINE;
use crate::app_side::{Outcome, Running, is_green, is_red, middle, start, view};
use crate::project::{Project, TRANSFORM, flat_scene};

/// Opens a project with `assets/good.bsn`, which has to work as before after each harm.
fn open(project: &Project) -> Outcome<Victim> {
    project.write("assets/good.bsn", flat_scene([0.0, 0.8, 0.0]))?;
    let running = start(ENGINE)?;
    running.engine.input(view(64, 64, 1.0));
    running.open(project)?;
    let usual = show_the_good_one(&running)?;
    Ok(Victim { running, usual })
}

/// An engine, and how long it took to show a good scene before anything happened.
struct Victim {
    running: Running,
    usual: Duration,
}

impl Deref for Victim {
    type Target = Running;

    fn deref(&self) -> &Running {
        &self.running
    }
}

fn show_the_good_one(running: &Running) -> Outcome<Duration> {
    let began = Instant::now();
    running.load("assets/good.bsn")?;
    let input = running.engine.input(view(65, 65, 1.0));
    running.wait_for_picture(input, |picture| is_green(middle(picture)))?;
    Ok(began.elapsed())
}

fn still_works(victim: &Victim) -> Outcome {
    let took = show_the_good_one(victim)?;
    // The first time was the longest, because the graphics card got ready.
    let limit = victim.usual.max(Duration::from_secs(5)) * 2;
    assert!(took < limit, "it is slow now: {took:?}");
    Ok(())
}

/// A scene that shows a file with a world of Bevy.
fn with_world(file: &str) -> String {
    format!(
        "#Camera bevy_camera::components::Camera2d
            --
            #World {TRANSFORM}
            bevy_world_serialization::components::DynamicWorldRoot(\"{file}\")"
    )
}

/// The app reads the scenes, so this comes from a mistake in it, or from another program that got in.
#[test]
fn what_is_no_scene_is_refused() -> Outcome {
    let project = Project::new()?;
    let running = open(&project)?;
    let good = running.pieces("assets/good.bsn")?.remove(0);
    let bytes = good.piece.clone().into_bytes();
    let (_, short) = bytes.split_last().ok_or("a piece")?;
    for piece in [short.to_vec(), vec![0xff; 1 << 20], Vec::new()] {
        let piece = piece.into();
        let answer = running.ask(ShowScene {
            piece,
            ..good.clone()
        });
        let refused = Err(AskError::Refused(Refusal::NotUnderstood));
        assert_eq!(answer, refused);
    }
    still_works(&running)
}

/// Bevy ends the program for some of these on a camera, and a scene that works in the game can have them. Only an
/// engine that draws shows it.
#[test]
fn a_camera_with_a_sky_and_clear_things_is_shown() -> Outcome {
    let project = Project::new()?;
    let camera = [
        "bevy_camera::components::Camera3d",
        "bevy_core_pipeline::oit::OrderIndependentTransparencySettings",
        "bevy_light::probe::AtmosphereEnvironmentMapLight",
        "bevy_pbr::atmosphere::AtmosphereSettings",
        "bevy_post_process::effect_stack::lens_distortion::LensDistortion",
        "bevy_camera_controller::pan_orbit_camera::extensions::independent_skybox::IndependentSkybox",
    ];
    let scene = format!(
        "#Sky bevy_light::atmosphere::Atmosphere
        --
        #Sun bevy_light::directional_light::DirectionalLight bevy_light::directional_light::SunDisk
        --
        #Camera {}",
        camera.join(" ")
    );
    project.write("assets/sky.bsn", scene)?;
    project.write("assets/outer.bsn", "#Outer :\"sky.bsn\"")?;
    let running = open(&project)?;
    for scene in ["assets/sky.bsn", "assets/outer.bsn"] {
        running.load(scene)?;
        running.settle()?;
        still_works(&running)?;
    }
    Ok(())
}

/// Such a file can name itself, hold resources and hold types that are no components.
#[test]
fn a_world_of_bevy_stays_out_of_the_view() -> Outcome {
    let thing = |number: u64| {
        format!(
            "{number}: (components: {{
                \"{TRANSFORM}\": (translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0),
                    scale: (1.0, 1.0, 1.0)),
                \"bevy_world_serialization::components::DynamicWorldRoot\": (Path(\"itself.scn.ron\")),
            }}),"
        )
    };
    let itself = format!(
        "(resources: {{}}, entities: {{ {} {} }})",
        thing(4_294_967_290),
        thing(4_294_967_291)
    );
    let red = "(resources: { \"bevy_camera::clear_color::ClearColor\":
        (Srgba((red: 1.0, green: 0.0, blue: 0.0, alpha: 1.0))) }, entities: {})";
    let no_component = "(resources: {}, entities: {
        4294967290: (components: { \"glam::Vec3\": (1.0, 2.0, 3.0) }) })";
    let project = Project::new()?;
    project.write("assets/itself.scn.ron", itself)?;
    project.write("assets/red.scn.ron", red)?;
    project.write("assets/no_component.scn.ron", no_component)?;
    // The settings of a file can name the reader of Bevy, whatever the file is called.
    project.write("assets/other.world", red)?;
    project.write(
        "assets/other.world.meta",
        "(meta_format_version: \"1.0\", asset: Load(
            loader: \"bevy_world_serialization::world_asset_loader::WorldAssetLoader\",
            settings: ()))",
    )?;
    let running = open(&project)?;
    for file in [
        "itself.scn.ron",
        "red.scn.ron",
        "no_component.scn.ron",
        "other.world",
    ] {
        project.write(&format!("assets/{file}.bsn"), with_world(file))?;
        running.load(&format!("assets/{file}.bsn"))?;
        // The one from the scene before can still come.
        let expected = format!("assets/{file}");
        loop {
            let Event::Problem {
                file: told, reason, ..
            } = running.hear_problem("no worlds of Bevy")?
            else {
                return Err("no problem".into());
            };
            assert_eq!(reason, Some(Reason::new(ReasonCode::WorldOfBevy)));
            if told.is_some_and(|told| told.as_str() == expected) {
                break;
            }
        }
        let picture = running.settle()?;
        assert!(!is_red(middle(&picture)), "{file} changed the background");
        still_works(&running)?;
    }
    Ok(())
}

#[test]
fn a_scene_cannot_take_the_window_of_the_view() -> Outcome {
    let project = Project::new()?;
    project.write(
        "assets/a.bsn",
        "#Window bevy_window::window::Window { title: \"mine\" } bevy_window::window::PrimaryWindow",
    )?;
    let running = open(&project)?;
    running.load("assets/a.bsn")?;
    running.hear_problem("window")?;
    let input = running.engine.input(view(90, 40, 1.0));
    let picture = running.wait_for_picture(input, |_| true)?;
    assert_eq!((picture.size().width(), picture.size().height()), (90, 40));
    still_works(&running)
}

/// The nodes of a model stand inside each other without a bracket.
#[test]
fn a_model_that_goes_too_deep_is_refused() -> Outcome {
    let scene = |file: &str| {
        format!(
            "#Deep {TRANSFORM}
            bevy_world_serialization::components::WorldAssetRoot(\"{file}#Scene0\")"
        )
    };
    let project = Project::new()?;
    project.write("assets/deep.gltf", chain(100_000)?)?;
    project.write("assets/a.bsn", scene("deep.gltf"))?;
    // This one is as deep as a model may be, and needs the stack of a thread of Bevy.
    project.write("assets/deepest.gltf", chain(256)?)?;
    project.write("assets/b.bsn", scene("deepest.gltf"))?;
    let running = open(&project)?;
    running.load("assets/a.bsn")?;
    running.hear_problem("inside each other")?;
    running.load("assets/b.bsn")?;
    running.settle()?;
    let is_problem = |news: &News| matches!(news, News::Event(Event::Problem { .. }));
    let news = running.all_news()?;
    assert_eq!(news.iter().find(|news| is_problem(news)), None);
    still_works(&running)
}

/// A model with so many parts, each inside the one before.
fn chain(length: usize) -> Outcome<String> {
    let mut nodes = String::new();
    for node in 1..length {
        write!(nodes, "{{\"children\":[{node}]}},")?;
    }
    Ok(format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\
         \"nodes\":[{nodes}{{}}]}}"
    ))
}

#[test]
fn files_without_end_are_refused_before_they_are_read() -> Outcome {
    let project = Project::new()?;
    project.write("assets/b.bsn", sprite("huge.png"))?;
    let running = open(&project)?;
    // It holds nothing, so it takes no room on the disk.
    File::create(project.path("assets/huge.png"))?.set_len(3_000_000_000)?;
    let limit = |mebibytes| Some(Reason::new(ReasonCode::FileTooLarge).with(mebibytes));
    running.load("assets/b.bsn")?;
    let Event::Problem { reason, .. } = running.hear_problem("larger than 2048 MiB")? else {
        return Err("no problem".into());
    };
    assert_eq!(reason, limit("2048"));
    still_works(&running)
}

fn sprite(file: &str) -> String {
    format!("#Picture {TRANSFORM} bevy_sprite::sprite::Sprite {{ image: \"{file}\" }}")
}
