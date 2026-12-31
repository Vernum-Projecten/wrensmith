// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The file that remembers where windows were.

use std::fs;

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use wrensmith_project::window_place::{
    Rect, WindowFile, WindowFileError, WindowMode, WindowOwner, WindowPlace, WindowPlaces,
};
use wrensmith_project::{Build, ChangeError, Folders, ProjectRoot};

use crate::{Outcome, time_is_over, waits_for_another_process};

#[expect(clippy::expect_used, reason = "the tests only pass usable numbers")]
fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(x, y, width, height).expect("usable numbers")
}

fn place(x: f32, mode: WindowMode) -> WindowPlace {
    WindowPlace {
        bounds: rect(x, 40.5, 1280.0, 800.0),
        mode,
        screen_id: "37D8832A".to_owned(),
        screen_bounds: rect(0.0, 0.0, 1440.0, 900.0),
    }
}

/// The format of version 1, as people have it on their computers. Never change this text.
const FIRST_VERSION: &str = r#"version = 1

[[window]]
mode = "maximized"
x = 100.1
y = 40.5
width = 1280.0
height = 800.0
screen = { id = "37D8832A", x = 0.0, y = 0.0, width = 1440.0, height = 900.0 }
"#;

#[test]
fn the_first_version_of_the_file_is_read_and_written() -> Outcome {
    let around = tempfile::tempdir()?;
    let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
    let place = place(100.1, WindowMode::Maximized);
    file.save(WindowOwner::App, &place)?;
    let path = around.path().join("data/windows.toml");
    assert_eq!(fs::read_to_string(&path)?, FIRST_VERSION);
    fs::write(&path, FIRST_VERSION)?;
    assert_eq!(file.read()?.get(WindowOwner::App), Some(&place));
    Ok(())
}

#[test]
fn each_project_has_its_own_place() -> Outcome {
    let around = tempfile::tempdir()?;
    let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
    assert_eq!(file.read()?, WindowPlaces::default());
    let mut roots = Vec::new();
    for name in ["one", "two", "three"] {
        let folder = around.path().join(name);
        fs::create_dir_all(&folder)?;
        roots.push(ProjectRoot::open(folder)?);
    }
    file.save(WindowOwner::App, &place(1.0, WindowMode::Normal))?;
    file.save(
        WindowOwner::Project(&roots[0]),
        &place(2.0, WindowMode::FullScreen),
    )?;
    file.save(
        WindowOwner::Project(&roots[1]),
        &place(3.0, WindowMode::Normal),
    )?;
    file.save(
        WindowOwner::Project(&roots[0]),
        &place(4.0, WindowMode::Normal),
    )?;
    let places = file.read()?;
    let x = |owner| places.get(owner).map(|place| place.bounds.x());
    assert_eq!(x(WindowOwner::App), Some(1.0));
    assert_eq!(x(WindowOwner::Project(&roots[0])), Some(4.0));
    assert_eq!(x(WindowOwner::Project(&roots[1])), Some(3.0));
    assert_eq!(x(WindowOwner::Project(&roots[2])), None);
    Ok(())
}

#[test]
fn a_place_waits_for_the_one_of_another_process() -> Outcome {
    let around = tempfile::tempdir()?;
    let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
    let place = place(5.0, WindowMode::Normal);
    waits_for_another_process(around.path(), || {
        file.save(WindowOwner::App, &place).unwrap();
    })?;
    assert_eq!(file.read()?.get(WindowOwner::App), Some(&place));
    Ok(())
}

#[test]
fn unknown_values_and_strange_entries_stay() -> Outcome {
    let around = tempfile::tempdir()?;
    let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
    let path = around.path().join("data/windows.toml");
    fs::create_dir_all(around.path().join("data"))?;
    let strange = "[[window]]\nproject = \"/strange\"\nx = \"left\"\n";
    let own = FIRST_VERSION.replace("mode", "tilt = 5\nmode");
    fs::write(&path, format!("{own}\n{strange}"))?;
    file.save(WindowOwner::App, &place(7.0, WindowMode::Normal))?;
    let text = fs::read_to_string(&path)?;
    assert!(
        text.contains(strange) && text.contains("tilt = 5"),
        "{text}"
    );
    let places = file.read()?;
    let found = places.get(WindowOwner::App).ok_or("no place")?;
    assert_eq!(found.mode, WindowMode::Normal);
    Ok(())
}

#[test]
fn the_oldest_places_go_when_there_are_too_many() -> Outcome {
    let around = tempfile::tempdir()?;
    let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
    let path = around.path().join("data/windows.toml");
    fs::create_dir_all(around.path().join("data"))?;
    let entries = (0..300).map(|number| format!("[[window]]\nproject = \"/{number}\"\n"));
    fs::write(&path, entries.collect::<String>())?;
    file.save(WindowOwner::App, &place(7.0, WindowMode::Normal))?;
    let text = fs::read_to_string(&path)?;
    assert_eq!(text.matches("[[window]]").count(), 200);
    assert!(!text.contains("\"/100\"") && text.contains("\"/101\""));
    assert!(file.read()?.get(WindowOwner::App).is_some());
    Ok(())
}

#[test]
fn a_broken_file_is_set_aside_and_a_newer_one_is_left() -> Outcome {
    let around = tempfile::tempdir()?;
    let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
    let path = around.path().join("data/windows.toml");
    fs::create_dir_all(around.path().join("data"))?;
    fs::write(&path, "[[window")?;
    assert!(matches!(file.read(), Err(WindowFileError::Broken { .. })));
    let place = place(7.0, WindowMode::Normal);
    let changed = file.save(WindowOwner::App, &place)?;
    let aside = changed.set_aside.ok_or("not set aside")?;
    assert_eq!(fs::read_to_string(aside)?, "[[window");
    assert_eq!(file.read()?.get(WindowOwner::App), Some(&place));

    fs::write(&path, "version = 2\n")?;
    let newer = matches!(file.read(), Err(WindowFileError::Newer { version: 2, .. }));
    assert!(newer);
    let refused = file.save(WindowOwner::App, &place);
    assert!(matches!(refused, Err(ChangeError::Newer { .. })));
    assert_eq!(fs::read_to_string(&path)?, "version = 2\n");
    Ok(())
}

#[test]
fn the_windows_without_a_project_have_places_of_their_own() -> Outcome {
    let around = tempfile::tempdir()?;
    let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
    let (main, about) = (
        place(1.0, WindowMode::Normal),
        place(2.0, WindowMode::Normal),
    );
    file.save(WindowOwner::App, &main)?;
    assert_eq!(file.read()?.get(WindowOwner::About), None);
    let settings = place(3.0, WindowMode::Normal);
    file.save(WindowOwner::Settings, &settings)?;
    file.save(WindowOwner::About, &about)?;
    file.save(WindowOwner::About, &about)?;
    let places = file.read()?;
    assert_eq!(places.get(WindowOwner::App), Some(&main));
    assert_eq!(places.get(WindowOwner::About), Some(&about));
    assert_eq!(places.get(WindowOwner::Settings), Some(&settings));
    let path = around.path().join("data/windows.toml");
    let text = fs::read_to_string(&path)?;
    assert_eq!(text.matches("is = \"about\"").count(), 1, "{text}");
    assert_eq!(text.matches("is = \"settings\"").count(), 1, "{text}");

    // A window of a later version is neither one of ours nor lost.
    let later = text.replace("is = \"about\"", "is = \"later\"");
    fs::write(&path, later)?;
    file.save(WindowOwner::App, &about)?;
    let places = file.read()?;
    assert_eq!(places.get(WindowOwner::App), Some(&about));
    assert_eq!(places.get(WindowOwner::About), None);
    assert!(fs::read_to_string(&path)?.contains("is = \"later\""));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: 64, ..ProptestConfig::default() })]

    /// A window does not wander by a small step at each start.
    #[test]
    fn a_place_survives_the_file_exactly(
        x in -9999.0..9999.0_f32,
        y in -9999.0..9999.0_f32,
        width in 0.0..9999.0_f32,
        id in ".*",
    ) {
        if time_is_over() {
            return Ok(());
        }
        let around = tempfile::tempdir().expect("a temporary folder");
        let file = WindowFile::new(&Folders::inside(around.path(), Build::Release));
        let place = WindowPlace {
            bounds: rect(x, y, width, 1.0 / 3.0),
            mode: WindowMode::Normal,
            screen_id: id,
            screen_bounds: rect(y, x, 1.0, width),
        };
        file.save(WindowOwner::App, &place).expect("saved");
        let places = file.read().expect("read");
        prop_assert_eq!(places.get(WindowOwner::App), Some(&place));
    }
}
