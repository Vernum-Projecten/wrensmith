// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps our knowledge of Bevy true.
//!
//! - `save` writes down what this version of Bevy has.
//! - `check` fails when Bevy, that file and our own list do not agree, or when a change between
//!   two saved versions has no rule.
//! - `compare <old> <new>` lists what changed, and fails when a change has no rule.

mod ask;
mod features;
mod gate;
#[cfg(test)]
mod loaded;
mod moves;
mod parts;
#[cfg(test)]
mod shares;
mod snapshot;
mod source;
#[cfg(test)]
mod verdict;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use features::{Cargo, LeftOut};
use moves::Moves;
use parts::{About, Parts};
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

fn ours<T: serde::de::DeserializeOwned>(name: &str) -> Result<T, String> {
    let path = data().join(name);
    toml::from_str(&read(&path)?).map_err(|error| format!("{}: {error}", path.display()))
}

fn rules(version: &str) -> Result<Moves, String> {
    let path = data().join(format!("moves/{version}.toml"));
    if !path.exists() {
        return Ok(Moves::default());
    }
    toml::from_str(&read(&path)?).map_err(|error| format!("{}: {error}", path.display()))
}

fn written(snapshot: &Snapshot) -> Result<String, String> {
    serde_json::to_string_pretty(snapshot)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

/// What Bevy has now, with a mark on the parts that only our list knows.
fn ask(parts: &Parts, cargo: &Cargo) -> Result<(Snapshot, About), String> {
    let mut snapshot = ask::ask(cargo)?;
    for (name, source) in &mut snapshot.unlisted {
        source.ours = parts.part.contains_key(name);
    }
    let about = About {
        abilities: ask::abilities(),
    };
    Ok((snapshot, about))
}

fn save() -> Result<Vec<String>, String> {
    let (snapshot, _) = ask(&ours("parts.toml")?, &Cargo::ask()?)?;
    let path = data().join(format!("{}.json", snapshot.bevy));
    std::fs::write(&path, written(&snapshot)?)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(Vec::new())
}

/// `0.21.0-rc.1` comes before `0.21.0`.
fn order(version: &str) -> (Vec<u32>, bool, Vec<u32>) {
    let numbers = |it: &str| it.split('.').filter_map(|it| it.parse().ok()).collect();
    let (main, early) = version.split_once('-').unwrap_or((version, ""));
    (numbers(main), early.is_empty(), numbers(early))
}

fn names_in(folder: &Path, ending: &str) -> Result<Vec<String>, String> {
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let wrong = |error: std::io::Error| format!("{}: {error}", folder.display());
    let mut out = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(wrong)? {
        let name = entry.map_err(wrong)?.file_name();
        out.extend(
            name.to_string_lossy()
                .strip_suffix(ending)
                .map(str::to_owned),
        );
    }
    out.sort_by_key(|it| order(it));
    Ok(out)
}

/// The version of Bevy that the app itself is built with.
fn version_of_the_app() -> Result<Option<String>, String> {
    let lock = read(&data().join("../../Cargo.lock"))?;
    let lock: toml::Table = toml::from_str(&lock).map_err(|error| error.to_string())?;
    let packages = lock.get("package").and_then(toml::Value::as_array);
    let bevy = packages
        .into_iter()
        .flatten()
        .find(|it| it.get("name").and_then(toml::Value::as_str) == Some("bevy"));
    let version = bevy.and_then(|it| it.get("version")?.as_str());
    Ok(version.map(str::to_owned))
}

fn check() -> Result<Vec<String>, String> {
    let parts: Parts = ours("parts.toml")?;
    let left_out: LeftOut = ours("features.toml")?;
    let cargo = Cargo::ask()?;
    let mut problems = cargo.problems(&left_out);
    let (snapshot, about) = ask(&parts, &cargo)?;
    problems.extend(parts.problems(&snapshot, &about));
    let versions = names_in(&data(), ".json")?;
    if versions.contains(&snapshot.bevy) {
        if read(&data().join(format!("{}.json", snapshot.bevy)))? != written(&snapshot)? {
            problems.push("the saved file differs from Bevy, run `save`".to_owned());
        }
    } else {
        problems.push(format!("no file for Bevy {}, run `save`", snapshot.bevy));
    }
    if let Some(app) = version_of_the_app()?.filter(|it| *it != snapshot.bevy) {
        problems.push(format!(
            "the app uses Bevy {app}, this is {}",
            snapshot.bevy
        ));
    }
    for pair in versions.windows(2) {
        if let [old, new] = pair {
            let left = rules(new)?.left(load(old)?, &load(new)?);
            problems.extend(left.into_iter().map(|it| format!("{old} to {new}: {it}")));
        }
    }
    for version in names_in(&data().join("moves"), ".toml")? {
        if !versions.iter().skip(1).any(|it| *it == version) {
            problems.push(format!(
                "rules without an older and a newer file: {version}"
            ));
        }
    }
    println!(
        "Bevy {}: {} parts, with {} of {} features",
        snapshot.bevy,
        parts.part.len(),
        cargo.used.len(),
        cargo.all().count()
    );
    Ok(problems)
}

fn compare(old: &str, new: &str) -> Result<Vec<String>, String> {
    let (old, new) = (load(old)?, load(new)?);
    let rules = rules(&new.bevy)?;
    let mut moved = old.clone();
    let _ = rules.rename(&mut moved, &new);
    for line in moves::news(&moved, &new) {
        println!("{line}");
    }
    for about in rules.gone.iter().chain(&rules.changed).chain(&rules.start) {
        println!("{}: {}", about.ty, about.say);
    }
    Ok(rules.left(old, &new))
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

#[cfg(test)]
mod tests {
    use super::order;

    #[test]
    fn versions_stand_in_order() {
        let mut found = ["0.21.0", "0.9.2", "0.21.0-rc.2", "0.21.0-rc.10", "0.20.1"];
        found.sort_by_key(|it| order(it));
        assert_eq!(
            found,
            ["0.9.2", "0.20.1", "0.21.0-rc.2", "0.21.0-rc.10", "0.21.0"]
        );
    }
}
