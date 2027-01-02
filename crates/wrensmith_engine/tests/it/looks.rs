// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the view looks with a small real scene, for a person to judge.
//!
//! `BEVY_SOURCES` is the folder with the sources of Bevy, whose examples hold the models, and
//! `WRENSMITH_PICTURES` the one for the pictures.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_link::message::{
    Button, CameraMove, CameraStand, Dragged, End, EndDrag, FollowDrag, HandleTool, HelperKind,
    Input, Position, SelectHow, SelectWhat, Shading, ThingNumber, ViewChange,
};

use wrensmith_scene::OpenScene;

use crate::ENGINE;
use crate::app_side::{Outcome, Running, pointer, start, view};
use crate::measure::{measure, save};
use crate::project::{Project, TRANSFORM, scene as scene_of, write_cube};

const SCENE: &str = "assets/island.bsn";

/// A model of Bevy with its name, its scale, its turn around the vertical axis in degrees and its
/// place.
type Model = (&'static str, &'static str, f32, f32, [f32; 3]);

const MODELS: [Model; 13] = [
    ("Fox", "animated/Fox.glb", 0.016, 35.0, [-1.6, 0.0, 1.2]),
    (
        "SecondFox",
        "animated/Fox.glb",
        0.016,
        120.0,
        [-0.9, 0.0, 0.1],
    ),
    (
        "ThirdFox",
        "animated/Fox.glb",
        0.016,
        60.0,
        [-2.6, 0.0, 0.4],
    ),
    ("SmallFox", "animated/Fox.glb", 0.007, 70.0, [0.4, 0.0, 2.3]),
    (
        "Helmet",
        "FlightHelmet/FlightHelmet.gltf",
        1.6,
        -20.0,
        [1.7, 0.0, 1.4],
    ),
    ("Alien", "AlienCake/alien.glb", 0.7, 20.0, [2.9, 0.27, 0.2]),
    (
        "Cake",
        "AlienCake/cakeBirthday.glb",
        0.6,
        0.0,
        [1.1, 0.0, 2.6],
    ),
    (
        "Ball",
        "GolfBall/GolfBall.glb",
        0.09,
        0.0,
        [-0.6, 0.088, 2.6],
    ),
    (
        "LargeBall",
        "GolfBall/GolfBall.glb",
        0.55,
        0.0,
        [-3.9, 0.54, -1.2],
    ),
    (
        "Ship",
        "ship/craft_speederD.gltf",
        1.3,
        215.0,
        [3.6, 0.0, -2.6],
    ),
    (
        "HugeShip",
        "ship/craft_speederD.gltf",
        5.0,
        160.0,
        [-1.0, 0.0, -13.0],
    ),
    ("Torus", "torus/torus.gltf", 0.35, 0.0, [0.9, 0.45, -1.4]),
    ("Ground", "AlienCake/tile.glb", 13.0, 0.0, [0.0, -2.6, 0.0]),
];

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

fn island(project: &Project) -> Outcome {
    let sources = env::var_os("BEVY_SOURCES").ok_or("where is Bevy?")?;
    copy(
        &Path::new(&sources).join("assets/models"),
        &project.path("assets/models"),
    )?;
    let place = |scale: f32, turn: f32, [x, y, z]: [f32; 3]| {
        let (sin, cos) = (turn.to_radians() / 2.0).sin_cos();
        format!(
            "{TRANSFORM} {{ translation: glam::Vec3 {{ x: {x:?}, y: {y:?}, z: {z:?} }}, \
             rotation: glam::Quat {{ x: 0.0, y: {sin:?}, z: 0.0, w: {cos:?} }}, \
             scale: glam::Vec3 {{ x: {scale:?}, y: {scale:?}, z: {scale:?} }} }}"
        )
    };
    let mut things = vec![
        // From the left and before, a good part down.
        format!(
            "#Sun bevy_light::directional_light::DirectionalLight {{ illuminance: 9000.0, \
             shadow_maps_enabled: true }} {TRANSFORM} {{ translation: glam::Vec3 {{ x: -4.6, \
             y: 2.6, z: -3.5 }}, rotation: glam::Quat {{ x: -0.37, y: -0.32, z: -0.14, w: 0.86 }} }}"
        ),
        // Straight down.
        format!(
            "#Lamp bevy_light::spot_light::SpotLight {{ intensity: 400000.0, range: 5.0, \
             outer_angle: 0.5, inner_angle: 0.3, shadow_maps_enabled: true }} {TRANSFORM} {{ \
             translation: glam::Vec3 {{ x: 2.6, y: 3.0, z: 1.0 }}, rotation: glam::Quat {{ \
             x: -0.70710677, y: 0.0, z: 0.0, w: 0.70710677 }} }}"
        ),
        format!(
            "#Eye bevy_camera::components::Camera3d {}",
            place(1.0, 40.0, [2.6, 1.5, 3.2])
        ),
    ];
    for (name, file, scale, turn, at) in MODELS {
        things.push(format!(
            "#{name} bevy_world_serialization::components::WorldAssetRoot(\
             \"models/{file}#Scene0\") {}",
            place(scale, turn, at)
        ));
    }
    let text = things.join(" -- ");
    project.write(SCENE, text)?;
    Ok(())
}

struct Shooting<'a> {
    running: &'a Running,
    folder: PathBuf,
    things: Vec<(String, ThingNumber)>,
}

impl Shooting<'_> {
    fn shoot(&self, name: &str) -> Outcome {
        save(self.running, &self.folder.join(format!("{name}.png")))
    }

    fn select(&self, names: &[&str]) -> Outcome {
        let numbers = names.iter().map(|name| {
            let found = self.things.iter().find(|(known, _)| known == name);
            found.map(|(_, thing)| *thing)
        });
        let numbers: Option<Vec<_>> = numbers.collect();
        let numbers = numbers.ok_or("a thing with this name")?;
        self.running
            .select_in(SCENE, SelectWhat::Things(numbers), SelectHow::Only)?;
        Ok(())
    }

    fn tool(&self, tool: HandleTool) -> Outcome {
        self.running.change(vec![ViewChange::Tool(tool)])
    }

    fn stand(&self, at: [f32; 3], target: [f32; 3]) -> Outcome {
        let place = |[x, y, z]: [f32; 3]| Position::new(x, y, z).ok_or("a place");
        let (at, target) = (place(at)?, place(target)?);
        self.running
            .look(CameraMove::Stand(CameraStand { at, target }))
    }
}

#[test]
#[ignore = "it has nothing to fail for"]
fn pictures_of_a_real_scene() -> Outcome {
    let folder = env::var_os("WRENSMITH_PICTURES").ok_or("where do the pictures go?")?;
    let folder = PathBuf::from(folder);
    fs::create_dir_all(&folder)?;
    let project = Project::new()?;
    island(&project)?;
    let running = start(ENGINE)?;
    running.engine.input(view(2000, 1200, 2.0));
    running.open(&project)?;
    if let Err(error) = running.load(SCENE) {
        println!("{error:?} {}", fs::read_to_string(project.path(SCENE))?);
        return Err(error);
    }
    let text = fs::read_to_string(project.path(SCENE))?;
    // The engine reads the same file, and gives the things the same numbers.
    let scene = OpenScene::from_file(&text)?;
    let document = scene.document();
    let things = document.all_things().into_iter().filter_map(|thing| {
        let name = document.thing(thing)?.name()?;
        Some((name.into_raw(), ThingNumber(thing.number())))
    });
    let shooting = Shooting {
        running: &running,
        folder,
        things: things.collect(),
    };
    let done = shoot_all(&shooting);
    if done.is_ok() {
        running.ask(End {})?;
    }
    println!("{:#?}", running.process.finish()?.1);
    done
}

const SKY: &str = "#Sky bevy_light::atmosphere::Atmosphere
--
#Sun bevy_light::directional_light::DirectionalLight { shadow_maps_enabled: true }
bevy_transform::components::transform::Transform { rotation: glam::Quat { x: SUN, y: 0.0, z: 0.0, w: COS } }
--
#Camera bevy_camera::components::Camera3d
bevy_pbr::atmosphere::AtmosphereSettings
bevy_light::probe::AtmosphereEnvironmentMapLight
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 0.0, y: 1.5, z: 6.0 } }
--
#Cube bevy_mesh::components::Mesh3d(\"models/cube.gltf#Mesh0/Primitive0\")
bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>(\"models/cube.gltf#Material0/std\")
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 0.0, y: 0.5, z: 0.0 } }
";

/// The sky of real air, with the sun high and low, and without it.
#[test]
#[ignore = "it has nothing to fail for"]
fn pictures_of_a_sky() -> Outcome {
    let folder = env::var_os("WRENSMITH_PICTURES").ok_or("where do the pictures go?")?;
    let folder = PathBuf::from(folder);
    fs::create_dir_all(&folder)?;
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.8, 0.8])?;
    let running = start(ENGINE)?;
    running.engine.input(view(1280, 720, 1.0));
    running.open(&project)?;
    for (name, height) in [("noon", 50.0_f32), ("evening", 3.0)] {
        let (sin, cos) = (-height.to_radians() / 2.0).sin_cos();
        let text = SKY
            .replace("SUN", &format!("{sin:?}"))
            .replace("COS", &format!("{cos:?}"));
        project.write(SCENE, text)?;
        running.load(SCENE)?;
        // Where the camera of the scene stands.
        let place = |z| Position::new(0.0, 1.5, z).ok_or("a place");
        running.look(CameraMove::Stand(CameraStand {
            at: place(6.0)?,
            target: place(0.0)?,
        }))?;
        // As the game shows it.
        let helps = |shown| {
            let all = [HelperKind::Grid, HelperKind::Lights, HelperKind::Cameras];
            running.change(all.map(|kind| ViewChange::Helper { kind, shown }).to_vec())
        };
        helps(false)?;
        running.settle()?;
        save(&running, &folder.join(format!("sky-{name}.png")))?;
        helps(true)?;
        running.select_in(SCENE, SelectWhat::All, SelectHow::Only)?;
        running.change(vec![ViewChange::Tool(HandleTool::Move)])?;
        running.settle()?;
        save(&running, &folder.join(format!("sky-{name}-selected.png")))?;
        running.select_in(SCENE, SelectWhat::All, SelectHow::Remove)?;
    }
    running.engine.input(view(2560, 1600, 2.0));
    for shown in [true, false] {
        let kind = HelperKind::Sky;
        running.change(vec![ViewChange::Helper { kind, shown }])?;
        running.settle()?;
        println!("\n2560 by 1600, with the sky: {shown}");
        measure(&running)?;
    }
    Ok(())
}

const USUAL: ([f32; 3], [f32; 3]) = ([1.2, 3.4, 8.2], [0.2, 0.5, 0.0]);

fn shoot_all(scene: &Shooting<'_>) -> Outcome {
    let usual = || scene.stand(USUAL.0, USUAL.1);
    usual()?;
    scene.shoot("01-scene")?;
    let one_by_one = [
        ("02-orange-fox", "Fox"),
        ("03-small-ball", "Ball"),
        ("04-light-ball", "LargeBall"),
        ("05-dark-helmet", "Helmet"),
        ("06-huge-ship", "HugeShip"),
        ("07-ground", "Ground"),
        ("08-lamp", "Lamp"),
        ("09-sun", "Sun"),
        ("10-camera", "Eye"),
        ("11-torus", "Torus"),
    ];
    scene.tool(HandleTool::Move)?;
    for (picture, thing) in one_by_one {
        scene.select(&[thing])?;
        scene.shoot(picture)?;
    }
    scene.select(&["Fox"])?;
    scene.tool(HandleTool::Turn)?;
    scene.shoot("12-turn")?;
    scene.tool(HandleTool::Scale)?;
    scene.shoot("13-scale")?;
    scene.tool(HandleTool::Move)?;
    scene.stand([-0.6, 0.9, 2.6], [-1.6, 0.5, 1.2])?;
    scene.shoot("14-near")?;
    scene.stand([10.0, 14.0, 34.0], [0.0, 0.0, 0.0])?;
    scene.shoot("15-far")?;
    usual()?;
    scene.select(&["Fox", "SecondFox", "ThirdFox"])?;
    scene.shoot("16-several-that-overlap")?;
    let everything = scene
        .running
        .select_in(SCENE, SelectWhat::All, SelectHow::Only)?;
    println!("{} things", everything.len());
    scene.shoot("17-everything")?;
    scene.tool(HandleTool::Select)?;
    scene.shoot("18-everything-with-the-select-tool")?;
    scene.select(&["Helmet"])?;
    scene.stand([3.0, 0.5, 4.0], [1.4, 0.1, 1.2])?;
    scene.shoot("19-on-the-ground")?;
    scene.stand([2.0, 6.0, 30.0], [0.0, 0.0, -6.0])?;
    scene.shoot("20-ground-from-far")?;
    usual()?;
    scene
        .running
        .change(vec![ViewChange::Shading(Shading::Unlit)])?;
    scene.shoot("21-unlit")?;
    scene
        .running
        .change(vec![ViewChange::Shading(Shading::Wireframe)])?;
    scene.shoot("22-wireframe")?;
    scene
        .running
        .change(vec![ViewChange::Shading(Shading::Lit)])?;
    drag(scene)
}

const fn left(down: bool) -> Input {
    let button = Button::Left;
    Input::Button { button, down }
}

/// Pictures while a thing is dragged by its handle. The name of each one says where the pointer is.
fn drag(scene: &Shooting<'_>) -> Outcome {
    scene.tool(HandleTool::Move)?;
    scene.select(&["Helmet"])?;
    // The helmet stands in the middle, and its X axis goes to the right.
    scene.stand([1.7, 1.6, 5.4], [1.7, 0.0, 1.4])?;
    scene.shoot("29-before-the-drag")?;
    let engine = &scene.running.engine;
    let (x, y) = (1120_u16, 600_u16);
    engine.input(pointer(f32::from(x), f32::from(y)));
    let press = engine.input(left(true));
    for (number, x) in [x, x + 120, x + 300, x + 480, x + 1000, x - 400, x - 900]
        .into_iter()
        .enumerate()
    {
        engine.input(pointer(f32::from(x), f32::from(y)));
        if number == 1 {
            // Nothing follows the handles before the app asked once.
            let question = FollowDrag {
                scene: scene_of(SCENE),
                press,
                with_copies: false,
                copies: None,
            };
            let news = scene.running.ask(question)?;
            assert!(matches!(news, Dragged::To { .. }), "{news:?}");
        }
        scene.shoot(&format!("3{number}-pointer-at-{x}-{y}"))?;
    }
    engine.input(left(false));
    scene.running.ask(EndDrag { press })?;
    // The same as before on a screen with one pixel for each unit.
    engine.input(view(1000, 600, 1.0));
    scene.stand(USUAL.0, USUAL.1)?;
    scene.select(&["Fox", "SecondFox", "ThirdFox"])?;
    scene.shoot("40-one-pixel-for-each-unit")
}

/// Saves the handles and the grid on a dark, a light and a green ground, for a person to judge.
#[test]
#[ignore = "it has nothing to fail for"]
fn pictures_of_the_handles() -> Outcome {
    let folder = env::var_os("WRENSMITH_PICTURES").ok_or("where do the pictures go?")?;
    let folder = PathBuf::from(folder);
    fs::create_dir_all(&folder)?;
    for (ground, colour) in [
        ("dark", [0.02, 0.02, 0.025]),
        ("light", [0.78, 0.78, 0.78]),
        ("grass", [0.25, 0.32, 0.045]),
    ] {
        let project = Project::new()?;
        write_cube(&project.path("assets"), colour)?;
        let text = format!(
            "#Ground bevy_world_serialization::components::\
             WorldAssetRoot(\"models/cube.gltf#Scene0\") {TRANSFORM} {{ translation: glam::Vec3 {{ \
             x: 0.0, y: -0.6, z: 0.0 }}, scale: glam::Vec3 {{ x: 40.0, y: 1.0, z: 40.0 }} }}"
        );
        project.write(SCENE, text)?;
        let running = start(ENGINE)?;
        running.engine.input(view(1000, 700, 2.0));
        running.open(&project)?;
        running.load(SCENE)?;
        let place = |x, y, z| Position::new(x, y, z).ok_or("a place");
        running.look(CameraMove::Stand(CameraStand {
            at: place(3.0, 3.0, 5.0)?,
            target: place(0.0, 0.0, 0.0)?,
        }))?;
        running.select_in(SCENE, SelectWhat::All, SelectHow::Only)?;
        for tool in [HandleTool::Move, HandleTool::Turn] {
            running.change(vec![
                ViewChange::Shading(Shading::Unlit),
                ViewChange::Tool(tool),
            ])?;
            save(&running, &folder.join(format!("{ground}-{tool:?}.png")))?;
        }
    }
    Ok(())
}
