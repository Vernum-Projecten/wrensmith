// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a failed assertion ends the test"
)]

use std::error::Error;
use std::fs;

use semver::Version;
use tempfile::TempDir;
use wrensmith_place::ProjectRoot;

use super::text::BROUGHT;
use super::{ByHand, Features, Wanted, propose};
use crate::loader::{LoaderSource, TextChange, WriteProblem};
use crate::look::{Found, look_at};

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

fn game(bevy: &str, line: &str) -> Outcome<(TempDir, ProjectRoot, String)> {
    let around = tempfile::tempdir()?;
    let manifest = format!("[package]\nname = \"island\"\nversion = \"0.1.0\"\n\n{bevy}");
    let manifest = manifest.replace('\n', line);
    fs::create_dir_all(around.path().join("src"))?;
    fs::write(around.path().join("src/main.rs"), "fn main() {}\n")?;
    fs::write(around.path().join("Cargo.toml"), &manifest)?;
    let root = ProjectRoot::open(around.path())?;
    Ok((around, root, manifest))
}

/// The library of the Wrensmith in these tests.
fn this() -> LoaderSource {
    LoaderSource::Release(Version::new(0, 2, 0))
}

fn library(tag: &str, features: &str) -> String {
    format!(
        "wrensmith_loader = {{ git = \"https://github.com/Vernum-Projecten/wrensmith\", tag = \"{tag}\"{features} }}\n"
    )
}

fn find(root: &ProjectRoot, features: &[&str]) -> Outcome<Features> {
    let Found::Game(game) = look_at(root.folder())?.found else {
        return Err("no game".into());
    };
    let wanted = |of, may_be_missing| Wanted {
        of,
        features: features.iter().map(|&one| one.to_owned()).collect(),
        may_be_missing,
    };
    let wanted = [wanted("bevy", false), wanted("wrensmith_loader", true)];
    Ok(propose(root, &game, &wanted, &this())?)
}

fn change(root: &ProjectRoot, features: &[&str]) -> Outcome<TextChange> {
    match find(root, features)? {
        Features::Change(change) => Ok(change),
        other => Err(format!("{other:?}").into()),
    }
}

#[test]
fn a_feature_comes_and_goes_and_the_rest_of_the_file_stays() -> Outcome {
    for (before, after) in [
        (
            "[dependencies]\nbevy = \"0.20.1\" # the engine\nrand = \"0.9\"\n",
            "[dependencies]\nbevy = { version = \"0.20.1\", features = [\"free_camera\"] } # the engine\nrand = \"0.9\"\n",
        ),
        (
            "[dependencies]\nbevy = { version = \"0.20.1\", features = [\"wav\"] }\n",
            "[dependencies]\nbevy = { version = \"0.20.1\", features = [\"wav\", \"free_camera\"] }\n",
        ),
        (
            "[dependencies.bevy]\nversion = \"0.20.1\"\nfeatures = [\n    \"wav\", # sounds\n    \"webp\"\n]\n",
            "[dependencies.bevy]\nversion = \"0.20.1\"\nfeatures = [\n    \"wav\", # sounds\n    \"webp\",\n    \"free_camera\"\n]\n",
        ),
        (
            "[dependencies]\nbevy = { path = \"../bevy\" }\n",
            "[dependencies]\nbevy = { path = \"../bevy\", features = [\"free_camera\"] }\n",
        ),
        (
            "[dependencies.bevy]\nversion = \"0.20.1\"\n",
            "[dependencies.bevy]\nversion = \"0.20.1\"\nfeatures = [\"free_camera\"]\n",
        ),
        // A comment stays behind what it is about.
        (
            "[dependencies.bevy]\nfeatures = [\n    \"wav\",\n    \"webp\" # pictures\n]\n",
            "[dependencies.bevy]\nfeatures = [\n    \"wav\",\n    \"webp\", # pictures\n    \"free_camera\"\n]\n",
        ),
        (
            "[dependencies.bevy]\nfeatures = [\n    \"webp\", # pictures, and\n    # more of them\n] # all\n",
            "[dependencies.bevy]\nfeatures = [\n    \"webp\", # pictures, and\n    \"free_camera\",\n    # more of them\n] # all\n",
        ),
        (
            "[dependencies]\nbevy = { version = \"0.20.1\", features = [\"wav\",] }\n",
            "[dependencies]\nbevy = { version = \"0.20.1\", features = [\"wav\", \"free_camera\",] }\n",
        ),
        (
            "[dependencies]\nbevy = { features = [ ], version = '0.20.1' }\n",
            "[dependencies]\nbevy = { features = [\"free_camera\" ], version = '0.20.1' }\n",
        ),
        (
            "[dependencies]\n  bevy.version = \"0.20.1\" # one\n  bevy.default-features = false # two\nrand = '0.9'\n",
            "[dependencies]\n  bevy.version = \"0.20.1\" # one\n  bevy.default-features = false # two\n  bevy.features = [\"free_camera\"]\nrand = '0.9'\n",
        ),
        (
            "[dependencies]\nbevy = { workspace = true }",
            "[dependencies]\nbevy = { workspace = true, features = [\"free_camera\"] }",
        ),
        (
            "[dependencies]\nengine = { package = \"bevy\", version = \"0.20.1\" }\n",
            "[dependencies]\nengine = { package = \"bevy\", version = \"0.20.1\", features = [\"free_camera\"] }\n",
        ),
    ] {
        for line in ["\n", "\r\n"] {
            let (around, root, manifest) = game(before, line)?;
            let change = change(&root, &["free_camera"])?;
            let (before, after) = (before.replace('\n', line), after.replace('\n', line));
            assert_eq!(change.after, manifest.replace(&before, &after));
            change.write(&root)?;
            assert_eq!(find(&root, &["free_camera"])?, Features::AreThere);
            change.back().write(&root)?;
            let now = fs::read_to_string(around.path().join("Cargo.toml"))?;
            assert_eq!(now, manifest);
        }
    }
    Ok(())
}

/// The library of an older Wrensmith does not have the feature, so one beside its tag would break the game.
#[test]
fn an_older_library_gets_no_features() -> Outcome {
    for of in ["v0.1.0", "v0.1.9"] {
        let bevy = "[dependencies]\nbevy = \"0.20.1\"\n";
        let (_around, root, _) = game(&format!("{bevy}{}", library(of, "")), "\n")?;
        let older = Features::OlderLibrary {
            from: of.trim_start_matches('v').parse()?,
            to: Version::new(0, 2, 0),
        };
        assert_eq!(find(&root, &["pan_camera"])?, older);
    }
    Ok(())
}

#[test]
fn two_crates_are_one_change_and_each_line_says_its_table() -> Outcome {
    let bevy = "[dependencies.bevy]\nversion = \"0.20.1\"\n\n[dependencies]\n";
    let (_around, root, _) = game(&format!("{bevy}{}", library("v0.2.0", "")), "\n")?;
    let change = change(&root, &["pan_camera"])?;
    let new = library("v0.2.0", ", features = [\"pan_camera\"]");
    assert_eq!(
        change.new_lines(),
        ["features = [\"pan_camera\"]", new.trim()]
    );
    let shown: Vec<&str> = change.lines().iter().map(|line| line.text).collect();
    assert!(shown.contains(&"[dependencies.bevy]") && shown.contains(&"[dependencies]"));
    Ok(())
}

/// The same line can stand in two tables, and only one of them is new.
#[test]
fn a_line_that_stands_elsewhere_too_is_shown() -> Outcome {
    let (_around, root, _) = game(
        "[dependencies.bevy]\nversion = \"0.20.1\"\n\n[dependencies.other]\nversion = \"1\"\nfeatures = [\"free_camera\"]\n",
        "\n",
    )?;
    assert_eq!(
        change(&root, &["free_camera"])?.new_lines(),
        ["features = [\"free_camera\"]"]
    );
    Ok(())
}

#[test]
fn a_line_of_the_person_stays_and_they_get_the_one_of_this_wrensmith() -> Outcome {
    let ours = library("v0.2.0", "").replace(" }", ", features = [\"pan_camera\"] }");
    for line in [
        "wrensmith_loader = { git = \"https://github.com/somebody/wrensmith\", tag = \"v0.1.0\" }\n".to_owned(),
        library("v0.1.0", "").replace("tag = \"v0.1.0\"", "branch = \"main\""),
        library("v0.1.0", "").replace("tag", "rev"),
        library("v0.9.0", ""),
        "wrensmith_loader = { path = \"../loader\" }\n".to_owned(),
        "wrensmith_loader = \"0.1.0\"\n".to_owned(),
    ] {
        let (_around, root, _) = game(&format!("[dependencies]\nbevy = \"0.20.1\"\n{line}"), "\n")?;
        let by_hand = [
            ByHand::Add {
                of: "bevy",
                features: vec!["pan_camera".to_owned()],
            },
            ByHand::Library {
                features: vec!["pan_camera".to_owned()],
                ours: ours.trim().to_owned(),
            },
        ];
        assert_eq!(find(&root, &["pan_camera"])?, Features::ByHand(by_hand.to_vec()), "{line}");
    }
    Ok(())
}

/// Each line keeps its own end, and the mark of some editors stays.
#[test]
fn mixed_ends_of_lines_and_a_mark_stay() -> Outcome {
    let (around, root, _) = game("[dependencies]\nbevy = \"0.20.1\"\n", "\n")?;
    let old = "\u{feff}[package]\nname = \"island\"\nversion = \"0.1.0\"\r\n[dependencies]\r\nbevy = \"0.20.1\"\r\nrand = \"0.9\"\n";
    fs::write(around.path().join("Cargo.toml"), old)?;
    let new = old.replace(
        "\"0.20.1\"",
        "{ version = \"0.20.1\", features = [\"wav\"] }",
    );
    assert_eq!(change(&root, &["wav"])?.after, new);
    Ok(())
}

#[test]
fn a_file_that_changed_since_the_question_stays_as_it_is() -> Outcome {
    let (around, root, manifest) = game("[dependencies]\nbevy = \"0.20.1\"\n", "\n")?;
    let change = change(&root, &["free_camera"])?;
    assert_eq!(
        change.new_lines(),
        ["bevy = { version = \"0.20.1\", features = [\"free_camera\"] }"]
    );
    let other = format!("{manifest}rand = \"0.9\"\n");
    fs::write(around.path().join("Cargo.toml"), &other)?;
    let error = change.write(&root).map_err(|error| error.reason);
    assert!(matches!(error, Err(WriteProblem::Changed)), "{error:?}");
    let now = fs::read_to_string(around.path().join("Cargo.toml"))?;
    assert_eq!(now, other);
    Ok(())
}

#[test]
fn a_bevy_for_one_system_alone_is_for_the_person() -> Outcome {
    let (_around, root, _) = game(
        "[target.'cfg(unix)'.dependencies]\nbevy = \"0.20.1\"\n",
        "\n",
    )?;
    let by_hand = ByHand::Add {
        of: "bevy",
        features: vec!["free_camera".to_owned()],
    };
    assert_eq!(
        find(&root, &["free_camera"])?,
        Features::ByHand(vec![by_hand])
    );
    Ok(())
}

/// A game with the usual Bevy reads a PNG, and nobody has to hear that it cannot.
#[test]
fn what_another_feature_brings_is_there() -> Outcome {
    for (line, feature, is_there) in [
        ("bevy = \"0.20.1\"", "png", true),
        ("bevy = \"0.20.1\"", "webp", false),
        (
            "bevy = { version = \"0.20.1\", default-features = false }",
            "png",
            false,
        ),
        (
            "bevy = { version = \"0.20.1\", default-features = false, features = [\"2d\"] }",
            "png",
            true,
        ),
        (
            "bevy = { version = \"0.20.1\", features = [\"audio-all-formats\"] }",
            "mp3",
            true,
        ),
    ] {
        let (_around, root, _) = game(&format!("[dependencies]\n{line}\n"), "\n")?;
        let found = find(&root, &[feature])?;
        assert_eq!(found == Features::AreThere, is_there, "{line} {feature}");
    }
    Ok(())
}

/// The packages of a workspace can share the line of Bevy.
#[test]
fn the_line_of_the_workspace_counts() -> Outcome {
    let around = tempfile::tempdir()?;
    let folder = around.path().join("game");
    fs::create_dir_all(folder.join("src"))?;
    fs::write(folder.join("src/main.rs"), "fn main() {}\n")?;
    let manifest = "[package]\nname = \"island\"\nversion = \"0.1.0\"\n\n[dependencies]\nbevy = { workspace = true }\n";
    fs::write(folder.join("Cargo.toml"), manifest)?;
    for (line, feature, is_there) in [
        ("\"0.20.1\"", "png", true),
        (
            "{ version = \"0.20.1\", default-features = false }",
            "png",
            false,
        ),
        (
            "{ version = \"0.20.1\", features = [\"webp\"] }",
            "webp",
            true,
        ),
        ("\"0.20.1\"", "webp", false),
    ] {
        let text = format!(
            "[workspace]\nmembers = [\"game\"]\n\n[workspace.dependencies]\nbevy = {line}\n"
        );
        fs::write(around.path().join("Cargo.toml"), text)?;
        let root = ProjectRoot::open(around.path())?;
        let found = find(&root, &[feature])?;
        assert_eq!(found == Features::AreThere, is_there, "{line} {feature}");
    }
    Ok(())
}

/// The list names everything in Bevy that turns on a feature for files.
#[test]
fn the_list_of_what_comes_along_is_of_bevy() -> Outcome {
    let bevy = include_str!("../../../../data/bevy/0.20.1.json");
    let bevy: serde_json::Value = serde_json::from_str(bevy)?;
    let all = bevy["features"].as_object().ok_or("no features")?;
    for feature in crate::scenes::features_for_files() {
        let brings = all.iter().filter(|(name, brought)| {
            let brought = brought.as_array();
            *name != feature && brought.is_some_and(|all| all.iter().any(|it| it == feature))
        });
        let brings: Vec<&str> = brings.map(|(name, _)| name.as_str()).collect();
        let ours = BROUGHT.iter().find(|(known, _)| *known == feature);
        assert_eq!(ours.map_or(&[][..], |(_, by)| *by), brings, "{feature}");
    }
    Ok(())
}
