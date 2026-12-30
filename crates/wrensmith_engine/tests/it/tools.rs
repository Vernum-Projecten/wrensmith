// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools of the view, as a person uses them and sees them.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use wrensmith_link::message::{
    Amount, Button, CameraMove, CameraStand, ChangeView, HandleSpace, HandleTool, HelperKind, End, Input, Key,
    Modifiers, MoveCamera, Point, Position, ReadSelection, ReadView, Scroll, Select, SelectHow, SelectWhat,
    Shading, ThingNumber, ViewChange, ViewSide,
};

use crate::ENGINE;
use crate::app_side::{LONG, Outcome, Running, pointer, start, view};
use crate::measure::save;
use crate::project::{Project, deep_scene, flat_scene, place, scene, write_cube};

const SCENE: &str = "assets/a.bsn";

/// Nine cubes with a sun, a lamp and a camera.
fn furnished() -> Outcome<String> {
    let mut text = deep_scene(9)?;
    text.truncate(text.trim_end().trim_end_matches(']').len());
    text.push_str(&format!(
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
    ));
    Ok(text)
}

impl Running {
    fn change(&self, changes: Vec<ViewChange>) -> Outcome {
        self.ask(ChangeView { changes })?;
        Ok(())
    }

    fn look(&self, to: CameraMove) -> Outcome {
        self.ask(MoveCamera { to })?;
        Ok(())
    }

    fn selection(&self) -> Outcome<Vec<ThingNumber>> {
        Ok(self.ask(ReadSelection { scene: scene(SCENE) })?.things)
    }

    fn select(&self, what: SelectWhat, how: SelectHow) -> Outcome<Vec<ThingNumber>> {
        let scene = scene(SCENE);
        Ok(self.ask(Select { scene, what, how })?.things)
    }
}

fn button(button: Button, down: bool) -> Input {
    Input::Button { button, down }
}

/// Saves how each way to look at a scene looks, for a person to judge.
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
