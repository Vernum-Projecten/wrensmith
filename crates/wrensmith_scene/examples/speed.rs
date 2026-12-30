// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures how long a large scene takes. Run it with `--release`.
//!
//! It takes the number of things, 100,000 when nothing is said. With a second word it only opens
//! the scene.

#![expect(clippy::print_stdout, reason = "it is a program that shows numbers")]

use std::error::Error;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use wrensmith_scene::file::Recovery;
use wrensmith_scene::{Author, Command, Edit, Gesture, HistoryLimits, Holder, OpenScene, Place};

/// The bytes that a scene may have.
const FULL: usize = 16 << 20;

fn scene_with(count: usize) -> Result<String, std::fmt::Error> {
    let filler = FULL
        .checked_div(count)
        .unwrap_or_default()
        .saturating_sub(141);
    let filler = "x".repeat(filler.min(4_000));
    let mut text = String::from("#Town\nChildren [\n");
    for thing in 0..count {
        let between = if thing == 0 { "" } else { "    --\n" };
        write!(
            text,
            "{between}    #Thing{thing:06}\n    Transform {{ translation: Vec3 {{ x: {thing}.5, y: \
             0.0, z: 1.0 }} }}\n    Label(\"{filler}\")\n    Seen // always\n"
        )?;
    }
    text.push_str("]\n");
    Ok(text)
}

fn measure<T>(what: &str, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let answer = work();
    println!("{what:.<46} {:>9.2?}", start.elapsed());
    answer
}

fn main() -> Result<(), Box<dyn Error>> {
    let count = std::env::args().nth(1).map(|count| count.parse());
    let text = scene_with(count.transpose()?.unwrap_or(100_000))?;
    println!("{} bytes", text.len());
    measure("read by the reader alone", || {
        wrensmith_bsn::read(&text).map(drop)
    })?;
    let mut scene = measure("open", || OpenScene::from_file(&text))?;
    if std::env::args().nth(2).is_some() {
        // Only this much, to see how much memory an open scene takes.
        return Ok(());
    }
    // The usual list would forget the first of these steps.
    scene.set_limits(HistoryLimits {
        steps: 100,
        bytes: usize::MAX,
    });
    let written = measure("write as text", || scene.document().write());
    println!("the same bytes: {}", written == text);
    let all = measure("list all things", || scene.document().all_things());
    let things = all.get(1..).unwrap_or_default().to_vec();
    let middle = things
        .get(things.len().div_euclid(2))
        .copied()
        .ok_or("no things")?;
    let value = |things: Vec<_>, x: usize| -> Result<Edit, Box<dyn Error>> {
        Ok(Edit::SetValue {
            things,
            part: "Transform".to_owned(),
            field: "translation.x".parse()?,
            value: format!("{x}.25"),
        })
    };
    let person = |edit: Edit| Command::new(Author::Person, vec![edit]);

    let one = person(value(vec![middle], 1)?);
    measure("set a value of one thing", || scene.run(&one))?;
    let mut longest = Duration::ZERO;
    let start = Instant::now();
    for x in 0..1_000 {
        let command = person(value(vec![middle], x)?).during(Gesture(1));
        let start = Instant::now();
        scene.run(&command)?;
        longest = longest.max(start.elapsed());
    }
    println!(
        "1,000 moves of a drag {:?}, the longest {longest:?}",
        start.elapsed()
    );
    let every = person(value(things.clone(), 2)?);
    measure("set a value of all things", || scene.run(&every))?;
    measure("undo that", || scene.undo())?;
    let duplicate = person(Edit::Duplicate {
        things: vec![middle],
    });
    measure("duplicate one thing", || scene.run(&duplicate))?;
    let rename = person(Edit::Rename {
        thing: middle,
        name: Some("Other".to_owned()),
    });
    measure("rename one thing", || scene.run(&rename))?;
    let half = things.iter().step_by(2).copied().collect();
    let to_top = person(Edit::Move {
        things: half,
        place: Place::LastIn(Holder::Top),
    });
    measure("move half of the things", || scene.run(&to_top))?;
    let remove = person(Edit::Remove { things });
    measure("remove all things", || scene.run(&remove))?;
    measure("undo that", || scene.undo())?;
    measure("undo everything", || scene.go_to(None))?;
    println!("the same bytes: {}", scene.document().write() == text);
    measure("do everything again", || {
        let last = scene.steps().last().map(|step| step.id);
        scene.go_to(last)
    })?;
    let recovery = measure("make the recovery data", || Recovery::of(&scene, "a.bsn"));
    println!("{} bytes", recovery.bytes().len());
    let back = measure("bring it back", || Recovery::open(recovery.bytes()))?;
    println!("with all steps: {}", !back.lost_steps);
    drop(back);
    scene.go_to(None)?;
    let other = text.replacen("#Thing000001\n", "#New\n    --\n    #Thing000001\n", 1);
    measure("read the file again with one new thing", || {
        scene.read_again(&other)
    })?;
    Ok(())
}
