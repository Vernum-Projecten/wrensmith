// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A real game with our engine inside, as the app shows it (ADR 0046).
//!
//! It builds all of Bevy, which takes long and needs a network. So it is for the run at night:
//! `cargo nextest run -p wrensmith_engine --run-ignored only -E 'test(/^game::/)'`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use wrensmith_link::app::Picture;
use wrensmith_link::message::{
    ChangeShown, DescribeTypes, ReadValues, SceneText, ThingNumber, ValueKind, ValueNow,
};
use wrensmith_scene::{Author, Command, Done, Edit, Handover, OpenScene};

use crate::app_side::{Outcome, Process, Running, let_in, view};
use crate::project::{Project, scene};

/// The crates of ours that a finished game may have, because they read its scenes (ADR 0049).
const ALLOWED: [&str; 2] = ["wrensmith_loader", "wrensmith_bsn"];

/// So many points of a colour are more than a few stray ones.
const ENOUGH: usize = 300;

/// The same for thin lines.
const ENOUGH_OF_LINES: usize = 30;

/// How many points show each part of the game.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    /// The crate, which a system of the game draws.
    crates: usize,
    /// The ring, which it draws only in one of its states.
    rings: usize,
    /// The line around the crate, by `bevy_mod_outline`.
    outlines: usize,
    /// The lines of the physics, by `avian3d`.
    physics: usize,
}

impl Seen {
    fn of(picture: &Picture) -> Self {
        let mut seen = Self::default();
        for &[blue, green, red, _] in picture.pixels().as_chunks::<4>().0 {
            let [blue, green, red] = [blue, green, red].map(u32::from);
            if red > 150 && (61..200).contains(&green) && blue < 60 {
                seen.physics += 1;
            } else if red > 100 && red > 2 * green && red > 2 * blue {
                seen.crates += 1;
            } else if green > 100 && green > 2 * red && green > 2 * blue {
                seen.rings += 1;
            } else if blue > 100 && blue > 2 * red && blue > 2 * green {
                seen.outlines += 1;
            }
        }
        seen
    }

    /// Whether everything is there, apart from the outline.
    const fn is_whole(self) -> bool {
        self.crates > ENOUGH && self.rings > ENOUGH && self.physics > ENOUGH_OF_LINES
    }
}

fn yard() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/yard")
}

/// Builds the game, and returns its program.
#[expect(clippy::disallowed_types, reason = "a test starts Cargo by itself")]
fn build(target: &Path, more: &[&str]) -> Outcome<PathBuf> {
    let cargo = env::var_os("CARGO").ok_or("no Cargo")?;
    let built = std::process::Command::new(cargo)
        .current_dir(yard())
        // Not with `--locked`: each release of ours changes the version of the library, and Cargo then changes only that.
        .arg("build")
        .args(more)
        .env("CARGO_TARGET_DIR", target)
        .status()?;
    if !built.success() {
        return Err(format!("Cargo ended with {built}").into());
    }
    let name = format!("yard{}", env::consts::EXE_SUFFIX);
    Ok(target.join("debug").join(name))
}

/// Returns the name of each crate of ours that a finished game must not have and this program has.
fn ours_in(program: &Path) -> Outcome<Vec<String>> {
    let program = fs::read(program)?;
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("");
    let mut found = Vec::new();
    for folder in fs::read_dir(crates)? {
        let name = folder?
            .file_name()
            .into_string()
            .map_err(|name| format!("a strange name: {}", name.display()))?;
        // The name of the app alone also stands in addresses.
        let is_looked_for = name != "wrensmith" && !ALLOWED.contains(&name.as_str());
        let is_there = || program.windows(name.len()).any(|it| it == name.as_bytes());
        if is_looked_for && is_there() {
            found.push(name);
        }
    }
    found.sort();
    Ok(found)
}

/// Starts a copy, because Windows does not let Cargo replace a program that runs.
fn show(program: &Path, folder: &Path) -> Outcome<Running> {
    let copy = folder.join(program.file_name().ok_or("no name")?);
    fs::copy(program, &copy)?;
    let copy = copy.to_str().ok_or("a strange path")?;
    let_in(Process::start(copy, |game| {
        game.env("WRENSMITH_VIEW", "1");
    })?)
}

#[test]
#[ignore = "slow, and it needs a network"]
fn a_game_shows_its_own_parts_and_keeps_nothing_of_us() -> Outcome {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("yard");
    let finished = ours_in(&build(&target, &[])?)?;
    assert!(finished.is_empty(), "the finished game has {finished:?}");
    let program = build(&target, &["--features", "wrensmith"])?;
    let with_us = ours_in(&program)?;
    assert!(
        with_us.iter().any(|name| name == "wrensmith_engine"),
        "the search does not find what is there: {with_us:?}"
    );

    let project = Project::new()?;
    fs::create_dir_all(project.path("assets/scenes"))?;
    let scene = "assets/scenes/yard.bsn";
    fs::copy(yard().join(scene), project.path(scene))?;
    let around = tempfile::tempdir()?;
    let running = show(&program, around.path())?;
    let size = running.engine.input(view(960, 600, 1.0));
    running.open(&project)?;
    running.load(scene)?;
    let first = running.wait_for_picture(size, |picture| Seen::of(picture).is_whole())?;

    // Time stands still, so the crate hangs in the air. It would reach the ground in less than a second.
    let before = Seen::of(&first).crates;
    let (begun, mut last) = (Instant::now(), Seen::of(&first));
    while begun.elapsed() < Duration::from_secs(5) {
        if let Some(picture) = running.engine.picture() {
            last = Seen::of(&picture);
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(last.is_whole(), "something went: {last:?}");
    assert!(
        last.crates.abs_diff(before) * 10 < before,
        "the crate moved: {before} and {last:?}"
    );
    // With DirectX 12, naga 30.0.2 draws it in some runs and loses it in others, in the finished game too (#241).
    assert!(cfg!(windows) || last.outlines > ENOUGH, "{last:?}");

    let names = ["yard::looks::Ring", "yard::play::Patrol"];
    let types = names.map(Into::into).into();
    let told = running.explain("describe", running.ask(DescribeTypes { types }))?;
    for name in names {
        let found = told.types.iter().find(|one| one.name.as_str() == name);
        let found = found.ok_or_else(|| format!("{name} is not known"))?;
        assert!(matches!(found.kind, ValueKind::Fields { .. }), "{found:?}");
        assert!(found.start.is_some(), "{name} has no start value");
    }
    a_value_of_the_game_changes(&running, scene, &fs::read_to_string(project.path(scene))?)
}

/// The inspector makes its field from what the game tells, and sends this edit.
fn a_value_of_the_game_changes(running: &Running, path: &str, text: &str) -> Outcome {
    const RING: &str = "yard::looks::Ring";
    let told = running.ask(DescribeTypes {
        types: vec![RING.into()],
    });
    let told = running.explain("describe the ring", told)?;
    let ring = told.types.iter().find(|one| one.name.as_str() == RING);
    let Some(ValueKind::Fields { fields }) = ring.map(|ring| &ring.kind) else {
        return Err(format!("{ring:?}").into());
    };
    let limits = &fields.first().ok_or("no field")?.limits;
    let limits = [&limits.least, &limits.most].map(|it| it.as_ref().map(SceneText::as_str));
    assert_eq!(limits, [Some("0.1"), Some("10.0")]);

    let mut opened = OpenScene::from_file(text)?;
    let things = opened.document().all_things();
    let guard = things.into_iter().find(|thing| {
        let thing = opened.document().thing(*thing);
        let name = thing.and_then(|thing| thing.name());
        name.is_some_and(|name| name == "Guard")
    });
    let guard = guard.ok_or("no guard")?;
    let radius = |version| {
        let values = running.ask(ReadValues {
            scene: scene(path),
            version,
            thing: ThingNumber(guard.number()),
        });
        let values = running.explain("read the values", values)?;
        let ring = values.parts.iter().find(|it| it.name.as_str() == RING);
        let ring = ring.ok_or("the guard has no ring")?;
        Outcome::Ok(ring.value.clone())
    };
    let is = |number: &str| ValueNow::Fields(vec![ValueNow::One(number.into())]);
    assert_eq!(radius(0)?, is("1.5"));
    let edit = Edit::SetValue {
        things: vec![guard],
        part: RING.to_owned(),
        field: "radius".parse()?,
        value: "2.5".to_owned(),
    };
    let done = opened.run(&Command::new(Author::Person, vec![edit]))?;
    let undone = |opened: &mut OpenScene| opened.undo()?.ok_or_else(|| "no step".into());
    let change = opened.document().hand_over_change(&done);
    let send = |from, change: Handover| {
        let change = running.ask(ChangeShown {
            scene: scene(path),
            from,
            to: from + 1,
            change: change.into_bytes().into(),
        });
        running.explain("change the ring", change)
    };
    send(0, change)?;
    assert_eq!(radius(1)?, is("2.5"));
    let done: Outcome<Done> = undone(&mut opened);
    let change = opened.document().hand_over_change(&done?);
    send(1, change)?;
    assert_eq!(radius(2)?, is("1.5"));
    Ok(())
}
