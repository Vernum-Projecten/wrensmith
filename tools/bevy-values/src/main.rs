// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps our knowledge of Bevy true.
//!
//! - `save` writes down what this version of Bevy has.
//! - `check` fails when Bevy, that file and our own list do not agree.
//! - `compare <old> <new>` lists what changed, and fails when a change has no rule.

mod ask;
mod moves;
mod parts;
mod snapshot;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use moves::Moves;
use parts::Parts;
use snapshot::Snapshot;

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bevy")
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn load(version: &str) -> Result<Snapshot, String> {
    let path = data().join(format!("{version}.json"));
    serde_json::from_str(&read(&path)?).map_err(|error| format!("{}: {error}", path.display()))
}

fn written(snapshot: &Snapshot) -> Result<String, String> {
    serde_json::to_string_pretty(snapshot)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

fn save() -> Result<Vec<String>, String> {
    let snapshot = ask::ask()?;
    let path = data().join(format!("{}.json", snapshot.bevy));
    std::fs::write(&path, written(&snapshot)?)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(Vec::new())
}

fn check() -> Result<Vec<String>, String> {
    let snapshot = ask::ask()?;
    let path = data().join("parts.toml");
    let parts: Parts =
        toml::from_str(&read(&path)?).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut problems = parts.problems(&snapshot);
    let file = data().join(format!("{}.json", snapshot.bevy));
    match std::fs::read_to_string(file) {
        Ok(saved) if saved == written(&snapshot)? => {}
        Ok(_) => problems.push("the saved file differs from Bevy, run `save`".to_owned()),
        Err(_) => problems.push(format!("no file for Bevy {}, run `save`", snapshot.bevy)),
    }
    println!("Bevy {}: {} parts", snapshot.bevy, parts.part.len());
    Ok(problems)
}

fn compare(old: &str, new: &str) -> Result<Vec<String>, String> {
    let (mut old, new) = (load(old)?, load(new)?);
    let path = data().join(format!("moves/{}.toml", new.bevy));
    if path.exists() {
        let moves: Moves = toml::from_str(&read(&path)?)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        moves.apply(&mut old, &new);
        for about in moves.gone.iter().chain(&moves.changed).chain(&moves.start) {
            println!("{}: {}", about.ty, about.say);
        }
    }
    for line in moves::news(&old, &new) {
        println!("{line}");
    }
    Ok(moves::breaks(&old, &new))
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        ["save"] => save(),
        ["check"] => check(),
        ["compare", old, new] => compare(old, new),
        _ => Err("use: bevy-values save | check | compare <old> <new>".to_owned()),
    };
    match result {
        Ok(problems) if problems.is_empty() => ExitCode::SUCCESS,
        Ok(problems) => {
            for problem in &problems {
                eprintln!("{problem}");
            }
            eprintln!("{} to settle", problems.len());
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}
