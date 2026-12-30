// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::time::Instant;

use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{TestCaseError, TestRunner};

use crate::support::{Answer, World, differences, has_time, link};

const NAMES: [&str; 8] = [
    "a",
    "b",
    "a/a",
    "a/b",
    "b/a",
    "b/a/a",
    "c/d/e",
    "\u{e9} \u{1f333}",
];

#[derive(Clone, Debug)]
enum Do {
    Write(&'static str, Vec<u8>),
    Folder(&'static str),
    Link(&'static str, &'static str),
    Remove(&'static str),
    Rename(&'static str, &'static str),
}

fn something() -> impl Strategy<Value = Do> {
    let name = || select(&NAMES[..]);
    let bytes = prop_oneof![
        5 => proptest::collection::vec(any::<u8>(), 0..4),
        1 => any::<u8>().prop_map(|byte| vec![byte; 300_000]),
    ];
    prop_oneof![
        4 => (name(), bytes).prop_map(|(name, bytes)| Do::Write(name, bytes)),
        1 => name().prop_map(Do::Folder),
        1 => (name(), name()).prop_map(|(at, to)| Do::Link(at, to)),
        2 => name().prop_map(Do::Remove),
        1 => (name(), name()).prop_map(|(from, to)| Do::Rename(from, to)),
    ]
}

/// Does it when it is possible. A program does not ask either.
fn act(world: &World, what: &Do) {
    let game = world.game();
    let _done = match what {
        Do::Write(name, bytes) => world.write(name, bytes),
        Do::Folder(name) => fs::create_dir_all(game.join(name)),
        Do::Link(name, to) => link(to.as_ref(), &game.join(name)),
        Do::Remove(name) => {
            let path = game.join(name);
            fs::remove_file(&path)
                .or_else(|_| fs::remove_dir(&path))
                .or_else(|_| fs::remove_dir_all(&path))
        }
        Do::Rename(from, to) => fs::rename(game.join(from), game.join(to)),
    };
}

/// Whatever somebody does, every checkpoint brings its own state back, in any order.
#[test]
fn every_state_comes_back() -> Answer {
    let steps = proptest::collection::vec(proptest::collection::vec(something(), 0..8), 2..4);
    let mut runner = TestRunner::new(ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|cases| cases.parse().ok())
            .unwrap_or(40),
        failure_persistence: None,
        max_shrink_iters: 300,
        ..ProptestConfig::default()
    });
    let start = Instant::now();
    runner.run(&steps, |steps| {
        if !has_time(start) {
            return Ok(());
        }
        run(&steps).map_err(|error| TestCaseError::fail(error.to_string()))
    })?;
    Ok(())
}

fn run(steps: &[Vec<Do>]) -> Answer {
    let world = World::new()?;
    let mut states = Vec::new();
    for step in steps {
        for what in step {
            act(&world, what);
        }
        states.push((world.record()?.id, world.there()?));
    }
    for (id, state) in states.iter().chain(states.iter().rev()) {
        let restored = world.restore(*id)?;
        let differ = differences(state, &world.there()?);
        if !differ.is_empty() || !restored.kept.is_empty() {
            return Err(format!("{id}: {differ:?}, and kept {:?}", restored.kept).into());
        }
    }
    Ok(())
}
