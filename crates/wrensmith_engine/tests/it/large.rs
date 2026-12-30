// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures edits of a scene with 100,000 things while it is in the view.
//!
//! ```text
//! cargo test --release -p wrensmith_engine --test it -- --ignored --nocapture large::
//! ```

use std::fmt::Write as _;
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_link::message::{
    EditScene, InputNumber, ListThings, SaveScene, SceneAuthor, SceneCommand, SceneEdit,
    ThingHolder, ThingNumber, ThingPlace, Undo,
};

use crate::ENGINE;
use crate::app_side::{Outcome, Running, start, view};
use crate::measure::{ps, spread};
use crate::project::{Project, TRANSFORM, place, scene};

const SCENE: &str = "assets/large.bsn";

struct Large {
    running: Running,
    size: InputNumber,
    all: Vec<ThingNumber>,
}

#[test]
#[ignore = "it takes a minute and has nothing to fail for"]
fn edits_of_a_large_scene() -> Outcome {
    let project = Project::new()?;
    let text = text()?;
    project.write(SCENE, &text)?;
    let large = Large::open(&project)?;
    let one = large.all.get(50_000..50_001).ok_or("one")?;
    let many = large.all.get(10_000..20_000).ok_or("many")?;
    large.time("one value", || large.set(one, 1.0, None))?;
    large.time("undo of it", || large.undo())?;
    let mut steps = Vec::new();
    for step in 0..120_u8 {
        let began = Instant::now();
        large.set(one, f32::from(step), Some(7))?;
        steps.push(began.elapsed());
        thread::sleep(Duration::from_millis(8));
    }
    println!("a step while dragging  {}", spread(&mut steps));
    large.running.settle()?;
    large.time("undo of the drag", || large.undo())?;
    large.time("a value of 10,000", || large.set(many, 1.0, None))?;
    large.time("undo of it", || large.undo())?;
    let things = many.to_vec();
    large.time("remove 10,000", || large.edit(SceneEdit::Remove { things }))?;
    large.time("undo of it", || large.undo())?;
    let place = ThingPlace::LastIn(ThingHolder::Thing {
        thing: *large.all.get(1).ok_or("the empty one")?,
        relationship: "bevy_ecs::hierarchy::Children".into(),
    });
    let things = many.to_vec();
    large.time("move 10,000 into one", || {
        large.edit(SceneEdit::Move { things, place })
    })?;
    large.time("undo of it", || large.undo())?;
    let things = one.to_vec();
    large.time("copy one", || large.edit(SceneEdit::Duplicate { things }))?;
    large.time("save", || {
        let scene = scene(SCENE);
        large.running.ask(SaveScene { scene })?;
        Ok(())
    })?;
    large.time("one change outside", || {
        project.write(SCENE, text.replacen("x: -300.0", "x: -301.0", 1))?;
        Ok(())
    })?;
    println!("memory                 {}", ps(&large.running, "rss=")?);
    Ok(())
}

/// A camera, an empty thing and 100,000 flat pictures.
fn text() -> Outcome<String> {
    let mut text = String::from("#Camera bevy_camera::components::Camera2d\n--\n#Empty\n");
    for row in 0..250_u16 {
        for column in 0..400_u16 {
            let place = place(
                f32::from(column) * 1.5 - 300.0,
                f32::from(row) * 1.5 - 187.0,
                0.0,
            );
            let sprite = "bevy_sprite::sprite::Sprite";
            write!(text, "--\n#D{row}x{column} {sprite} {place}\n")?;
        }
    }
    Ok(text)
}

impl Large {
    fn open(project: &Project) -> Outcome<Self> {
        let running = start(ENGINE)?;
        let size = running.engine.input(view(640, 400, 1.0));
        running.open(project)?;
        let began = Instant::now();
        running.load(SCENE)?;
        println!("open                   {:.1?}", began.elapsed());
        running.wait_for_picture(size, |_| true)?;
        running.settle()?;
        let mut all = Vec::new();
        loop {
            let some = running.ask(ListThings {
                scene: scene(SCENE),
                of: ThingHolder::Top,
                from: u32::try_from(all.len())?,
                most: 1000,
            })?;
            if some.things.is_empty() {
                break;
            }
            all.extend(some.things.into_iter().map(|info| info.thing));
        }
        Ok(Self { running, size, all })
    }

    /// Prints how long the engine takes to answer, and to show it.
    fn time(&self, what: &str, work: impl FnOnce() -> Outcome) -> Outcome {
        while self.running.engine.picture().is_some() {}
        let began = Instant::now();
        work()?;
        let answer = began.elapsed();
        self.running.wait_for_picture(self.size, |_| true)?;
        let picture = began.elapsed();
        println!("{what:<22} {answer:.1?}, a picture after {picture:.1?}");
        self.running.settle()?;
        Ok(())
    }

    fn set(&self, things: &[ThingNumber], value: f32, gesture: Option<u64>) -> Outcome {
        let edit = SceneEdit::SetValue {
            things: things.to_vec(),
            part: TRANSFORM.into(),
            field: "translation.x".into(),
            value: format!("{value:?}").into(),
        };
        let command = SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture,
        };
        let scene = scene(SCENE);
        self.running.ask(EditScene { scene, command })?;
        Ok(())
    }

    fn edit(&self, edit: SceneEdit) -> Outcome {
        self.running.edit(SCENE, edit)?;
        Ok(())
    }

    fn undo(&self) -> Outcome {
        let scene = scene(SCENE);
        self.running.ask(Undo { scene })?;
        Ok(())
    }
}
