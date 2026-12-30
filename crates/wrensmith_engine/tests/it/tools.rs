// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools of the view, as a person uses them and sees them.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wrensmith_link::app::{News, Picture};
use wrensmith_link::message::{
    Button, CameraMove, CameraStand, ChangeView, End, Event, HandleTool, Input, MoveCamera, Point,
    Position, ReadSelection, ReadView, Select, SelectHow, SelectWhat, Shading, ThingNumber, Undo,
    ViewChange, ViewSide,
};

use crate::ENGINE;
use crate::app_side::{Outcome, Running, pixel, pointer, start, view};
use crate::measure::save;
use crate::project::{Project, deep_scene, place, scene, write_cube};

const SCENE: &str = "assets/a.bsn";

/// Nine cubes with a sun, a lamp and a camera.
fn furnished() -> Outcome<String> {
    let mut text = deep_scene(9)?;
    text.truncate(text.trim_end().trim_end_matches(']').len());
    write!(
        text,
        "--
        #Lamp
        bevy_light::spot_light::SpotLight {{ intensity: 100000.0, range: 6.0 }}
        {}
        --
        #Eye
        bevy_camera::components::Camera3d
        {}
        --
        #Nothing
        {}
        ]",
        place(3.0, 2.0, 1.0),
        place(-3.5, 1.0, 1.0),
        place(0.0, 2.0, 0.0),
    )?;
    Ok(text)
}

impl Running {
    pub(crate) fn change(&self, changes: Vec<ViewChange>) -> Outcome {
        self.ask(ChangeView { changes })?;
        Ok(())
    }

    pub(crate) fn look(&self, to: CameraMove) -> Outcome {
        self.ask(MoveCamera { to })?;
        Ok(())
    }

    fn selection(&self) -> Outcome<Vec<ThingNumber>> {
        Ok(self
            .ask(ReadSelection {
                scene: scene(SCENE),
            })?
            .things)
    }

    pub(crate) fn select(&self, what: SelectWhat, how: SelectHow) -> Outcome<Vec<ThingNumber>> {
        self.select_in(SCENE, what, how)
    }

    pub(crate) fn select_in(
        &self,
        scene: &str,
        what: SelectWhat,
        how: SelectHow,
    ) -> Outcome<Vec<ThingNumber>> {
        let scene = crate::project::scene(scene);
        Ok(self.ask(Select { scene, what, how })?.things)
    }

    fn click(&self, x: f32, y: f32) {
        self.engine.input(pointer(x, y));
        self.engine.input(button(Button::Left, true));
        self.engine.input(button(Button::Left, false));
    }
}

fn button(button: Button, down: bool) -> Input {
    Input::Button { button, down }
}

/// Saves how each way to look at a scene looks, for a person to judge.
/// The colour of the line around the selection, as it comes out of the view.
fn is_line([red, green, blue]: [u8; 3]) -> bool {
    red > 220 && (120..190).contains(&green) && blue < 90
}

fn count(picture: &Picture, is_it: fn([u8; 3]) -> bool) -> usize {
    let (pixels, _) = picture.pixels().as_chunks::<4>();
    let colours = pixels
        .iter()
        .map(|[blue, green, red, _]| [*red, *green, *blue]);
    colours.filter(|colour| is_it(*colour)).count()
}

/// Two cubes on the ground, seen from the front.
fn two_cubes(project: &Project) -> Outcome<Running> {
    write_cube(&project.path("assets"), [0.1, 0.1, 0.6])?;
    let cube = "bevy_world_serialization::components::WorldAssetRoot(\"models/cube.gltf#Scene0\")";
    let (left, right) = (place(-1.5, 0.0, 0.0), place(1.5, 0.0, 0.0));
    let sun = "#Sun bevy_light::directional_light::DirectionalLight";
    let text = format!(
        "bevy_ecs::hierarchy::Children [ #Left {cube} {left} -- #Right {cube} {right} -- {sun} {} ]",
        place(0.0, 5.0, 0.0)
    );
    project.write(SCENE, text)?;
    let running = start(ENGINE)?;
    running.engine.input(view(640, 400, 1.0));
    running.open(project)?;
    running.load(SCENE)?;
    let place = |x, y, z| Position::new(x, y, z).ok_or("a place");
    running.look(CameraMove::Stand(CameraStand {
        at: place(0.0, 0.0, 8.0)?,
        target: place(0.0, 0.0, 0.0)?,
    }))?;
    // Nobody can click a model that is still loading.
    running.settle()?;
    Ok(running)
}

#[test]
fn a_click_draws_a_line_around_a_model() -> Outcome {
    let project = Project::new()?;
    let running = two_cubes(&project)?;
    assert_eq!(count(&running.settle()?, is_line), 0);
    // 400 pixels are 6.63 units at this distance, so a unit is 60 pixels.
    running.click(320.0 + 90.0, 200.0);
    let picture = running.settle()?;
    assert_eq!(running.selection()?.len(), 1);
    let line = count(&picture, is_line);
    assert!(line > 150, "only {line} pixels");
    // The cube itself keeps its colour, and the other one has no line.
    assert!(!is_line(pixel(&picture, 410, 200)));
    let left = (0..320).flat_map(|x| (0..400).map(move |y| (x, y)));
    let left = left
        .filter(|(x, y)| is_line(pixel(&picture, *x, *y)))
        .count();
    assert_eq!(left, 0, "at the other cube");
    running.click(320.0, 20.0);
    assert_eq!(count(&running.settle()?, is_line), 0);
    assert_eq!(running.selection()?, []);
    // Nearly from the side, one cube covers a part of the other. The line goes between them too.
    running.select(SelectWhat::All, SelectHow::Only)?;
    let place = |x, y, z| Position::new(x, y, z).ok_or("a place");
    running.look(CameraMove::Stand(CameraStand {
        at: place(8.0, 0.0, 2.5)?,
        target: place(0.0, 0.0, 0.0)?,
    }))?;
    let picture = running.settle()?;
    let row: Vec<bool> = (0..640).map(|x| is_line(pixel(&picture, x, 190))).collect();
    let lines = row.windows(2).filter(|pair| *pair == [false, true]).count();
    assert_eq!(lines, 3, "left, between and right");
    Ok(())
}

#[test]
fn a_handle_moves_a_model_and_one_undo_brings_it_back() -> Outcome {
    let project = Project::new()?;
    let running = two_cubes(&project)?;
    running.change(vec![ViewChange::Tool(HandleTool::Move)])?;
    running.click(410.0, 200.0);
    let before = running.settle()?;
    // The arrow to the right, away from the middle.
    running.engine.input(pointer(470.0, 200.0));
    running.settle()?;
    let pressed = running.engine.input(button(Button::Left, true));
    // Bevy begins where the pointer is in the round of the press.
    running.wait_for_picture(pressed, |_| true)?;
    for step in 1..=12_u8 {
        let moved = running
            .engine
            .input(pointer(470.0 + 5.0 * f32::from(step), 200.0));
        running.wait_for_picture(moved, |_| true)?;
    }
    running.engine.input(button(Button::Left, false));
    let after = running.settle()?;
    // A unit further. Its left side was at 380 pixels and is at 440 now.
    let is_blue = |[red, _, blue]: [u8; 3]| blue > red.saturating_add(20);
    assert!(
        is_blue(pixel(&before, 392, 185)),
        "{:?}",
        pixel(&before, 392, 185)
    );
    assert!(
        !is_blue(pixel(&after, 392, 185)),
        "{:?}",
        pixel(&after, 392, 185)
    );
    assert_eq!(running.selection()?.len(), 1);
    let undone = running.ask(Undo {
        scene: scene(SCENE),
    })?;
    assert!(undone.step.is_some());
    let back = running.settle()?;
    assert!(
        is_blue(pixel(&back, 392, 185)),
        "{:?}",
        pixel(&back, 392, 185)
    );
    let nothing = running.ask(Undo {
        scene: scene(SCENE),
    })?;
    assert!(
        nothing.step.is_none(),
        "the whole drag is one step: {nothing:?}"
    );
    Ok(())
}

#[test]
fn the_app_hears_what_the_mouse_did() -> Outcome {
    let project = Project::new()?;
    let running = two_cubes(&project)?;
    while running.news().is_some() {}
    running.click(410.0, 200.0);
    running.settle()?;
    let mut heard = Vec::new();
    while let Some(news) = running.news() {
        if let News::Event(Event::SelectionChanged { selection, .. }) = news {
            heard.push(selection.things.len());
        }
    }
    assert_eq!(heard, [1]);
    Ok(())
}

/// Every way to look at a scene comes to rest again, so that it costs nothing afterwards.
#[test]
fn the_view_rests_with_every_tool() -> Outcome {
    let project = Project::new()?;
    let running = two_cubes(&project)?;
    running.select(SelectWhat::All, SelectHow::Only)?;
    for tool in [HandleTool::Move, HandleTool::Turn, HandleTool::Scale] {
        running.change(vec![ViewChange::Tool(tool)])?;
        running.settle()?;
    }
    running.change(vec![ViewChange::Shading(Shading::Unlit)])?;
    running.settle()?;
    if running.ask(ReadView {})?.has_wireframe {
        running.change(vec![ViewChange::Shading(Shading::Wireframe)])?;
        running.settle()?;
    }
    running.look(CameraMove::Side(ViewSide::Top))?;
    running.settle()?;
    Ok(())
}

#[test]
#[ignore = "it has nothing to fail for"]
fn pictures_of_the_tools() -> Outcome {
    let folder = env::var_os("WRENSMITH_PICTURES").ok_or("where do the pictures go?")?;
    let folder = PathBuf::from(folder);
    fs::create_dir_all(&folder)?;
    let project = Project::new()?;
    write_cube(&project.path("assets"), [0.8, 0.3, 0.1])?;
    project.write(SCENE, furnished()?)?;
    let running = start(ENGINE)?;
    let done = take_pictures(&running, &project, &folder);
    if done.is_ok() {
        running.ask(End {})?;
    }
    println!("{:#?}", running.process.finish()?.1);
    done
}

fn take_pictures(running: &Running, project: &Project, folder: &Path) -> Outcome {
    running.engine.input(view(1280, 800, 2.0));
    running.open(project)?;
    running.load(SCENE)?;
    // From above and beside, so that every side of a cube has another light.
    let place = |x, y, z| Position::new(x, y, z).ok_or("a place");
    running.look(CameraMove::Stand(CameraStand {
        at: place(3.5, 4.0, 7.0)?,
        target: place(0.0, 0.0, 0.0)?,
    }))?;
    let shoot = |name: &str| save(running, &folder.join(format!("{name}.png")));
    shoot("1-opened")?;
    let everything = running.select(SelectWhat::All, SelectHow::Only)?;
    shoot("2-all-selected")?;
    println!("{everything:?}");
    let at = Point::new(700.0, 560.0).ok_or("a place")?;
    let one = running.select(SelectWhat::At(at), SelectHow::Only)?;
    println!("in the middle: {one:?}");
    for (number, tool) in [HandleTool::Move, HandleTool::Turn, HandleTool::Scale]
        .into_iter()
        .enumerate()
    {
        running.change(vec![ViewChange::Tool(tool)])?;
        shoot(&format!("3-tool-{number}"))?;
    }
    running.look(CameraMove::Selection)?;
    shoot("4-focus")?;
    running.look(CameraMove::Everything)?;
    shoot("5-everything")?;
    for (name, shading) in [("unlit", Shading::Unlit), ("wireframe", Shading::Wireframe)] {
        running.change(vec![ViewChange::Shading(shading)])?;
        shoot(&format!("6-{name}"))?;
    }
    running.change(vec![ViewChange::Shading(Shading::Lit)])?;
    for side in [ViewSide::Top, ViewSide::Front, ViewSide::Right] {
        running.look(CameraMove::Side(side))?;
        shoot(&format!("7-{side:?}"))?;
    }
    running.look(CameraMove::Side(ViewSide::Free))?;
    shoot("8-free-again")?;
    let middle = pointer(700.0, 300.0);
    running.engine.input(middle);
    running.engine.input(button(Button::Left, true));
    running.engine.input(pointer(1000.0, 600.0));
    shoot("9-box")?;
    running.engine.input(button(Button::Left, false));
    shoot("9-box-done")?;
    println!("{:?}", running.ask(ReadView {})?);
    Ok(())
}

/// What the tools need is made while the scene opens, and none of it with the light of Bevy, which
/// takes many seconds on Windows.
#[test]
fn a_tool_is_ready_when_the_scene_is() -> Outcome {
    let project = Project::new()?;
    let running = two_cubes(&project)?;
    let news = || -> Outcome<Vec<String>> {
        running.settle()?;
        // The log comes over another way than the pictures.
        std::thread::sleep(Duration::from_millis(100));
        let lines = running.process.new_lines();
        let news = lines
            .iter()
            .filter_map(|line| line.split_once("a new pipeline name="));
        Ok(news.map(|(_, name)| name.to_owned()).collect())
    };
    assert!(news()?.len() > 20, "the log says nothing");
    running.click(410.0, 200.0);
    // The mesh of the model can have other parts than the sample.
    let made = news()?;
    assert!(made.len() <= 1, "{made:?}");
    let is_plain = |name: &String| name == "\"opaque_mesh_pipeline\"";
    assert!(made.iter().all(is_plain), "{made:?}");
    for tool in [HandleTool::Move, HandleTool::Turn, HandleTool::Scale] {
        running.change(vec![ViewChange::Tool(tool)])?;
        assert_eq!(news()?, [""; 0], "{tool:?}");
    }
    Ok(())
}

/// What each tool and each way to show costs when it is used for the first time. Of a number above five
/// seconds a fifth is the first picture, and the rest is `touch`, which waits to see that all is still.
#[test]
#[ignore = "it has nothing to fail for"]
fn the_first_time_of_each_tool() -> Outcome {
    let project = Project::new()?;
    let mut began = Instant::now();
    let running = two_cubes(&project)?;
    let mut tell = |step: &str| -> Outcome {
        running.settle()?;
        let took = began.elapsed();
        // The log comes over another way than the pictures.
        std::thread::sleep(Duration::from_millis(100));
        let lines = running.process.new_lines();
        let after = |start| lines.iter().filter_map(move |line| line.split_once(start));
        let count = after("a new pipeline ").count();
        println!("{step}: {took:.1?}, {count} new pipelines");
        for (_, about) in after("a new pipeline ").chain(after("a pipeline is ready ")) {
            println!("  {about}");
        }
        began = Instant::now();
        Ok(())
    };
    let change = |change| running.change(vec![change]);
    tell("open a scene")?;
    tell("nothing")?;
    running.click(410.0, 200.0);
    tell("click a model")?;
    for tool in [HandleTool::Move, HandleTool::Turn, HandleTool::Scale] {
        change(ViewChange::Tool(tool))?;
        tell(&format!("{tool:?}"))?;
    }
    running.select(SelectWhat::All, SelectHow::Only)?;
    tell("select everything")?;
    for shading in [Shading::Unlit, Shading::Wireframe] {
        if shading == Shading::Unlit || running.ask(ReadView {})?.has_wireframe {
            change(ViewChange::Shading(shading))?;
            tell(&format!("{shading:?}"))?;
        }
    }
    running.look(CameraMove::Side(ViewSide::Top))?;
    tell("from above")
}
