// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use toml_edit::{DocumentMut, Item, Value};

use super::setting::{Check, Layer};
use super::{
    ALL, Kind, Level, ProblemKind, Reach, Setting, Settings, TEXT_SIZE, TextSize, ValueProblem,
};

/// A setting that names a program. No real one exists yet.
const PROGRAM: Setting<String> = Setting::new(
    "tools.program",
    Reach::UserOnly,
    || "default".to_owned(),
    |item: &Item| {
        let text = item.as_str().map(ToOwned::to_owned);
        text.ok_or(ValueProblem::WrongKind(Kind::Text))
    },
    |program: &String| Value::from(program.as_str()),
);

fn settings(files: &[(Level, &str)]) -> Settings {
    let layers = files
        .iter()
        .map(|(level, text)| Layer {
            level: *level,
            file: PathBuf::from("settings.toml"),
            settings: text.parse::<DocumentMut>().unwrap().into_item(),
        })
        .collect();
    let mut known: Vec<&dyn Check> = ALL.to_vec();
    known.push(&PROGRAM);
    Settings::new(layers, Vec::new(), &known)
}

#[test]
fn a_project_cannot_name_a_program() {
    for level in [Level::SharedProject, Level::LocalProject] {
        let settings = settings(&[
            (Level::User, "tools.program = \"mine\""),
            (level, "tools.program = \"theirs\""),
        ]);
        assert_eq!(settings.get(&PROGRAM), "mine");
        assert_eq!(settings.level(&PROGRAM), Level::User);
        let [problem] = settings.problems() else {
            panic!("one problem: {:?}", settings.problems());
        };
        assert_eq!(problem.level, level);
        let reported = matches!(
            problem.kind,
            ProblemKind::NotAllowed {
                setting: "tools.program"
            }
        );
        assert!(reported);
    }
}

#[test]
fn a_program_of_a_project_does_not_count_without_one_of_the_user() {
    let settings = settings(&[(Level::LocalProject, "tools.program = \"theirs\"")]);
    assert_eq!(settings.get(&PROGRAM), "default");
    assert_eq!(settings.level(&PROGRAM), Level::Default);
}

#[test]
fn the_last_level_with_a_good_value_wins() {
    let files = [
        (Level::User, "interface.text_size = 110"),
        (Level::SharedProject, "interface.text_size = 120"),
        (Level::LocalProject, "interface.text_size = 1000"),
    ];
    let size = |files| {
        let settings = settings(files);
        (
            settings.get(&TEXT_SIZE).percent(),
            settings.level(&TEXT_SIZE),
        )
    };
    assert_eq!(size(&[]), (100, Level::Default));
    assert_eq!(size(&files[..1]), (110, Level::User));
    assert_eq!(size(&files[..2]), (120, Level::SharedProject));
    assert_eq!(size(&files), (120, Level::SharedProject));
    assert_eq!(settings(&files).problems().len(), 1);
}

/// These names stand in files of users. Add to the list, and never change it.
#[test]
fn the_names_and_reach_of_settings_are_permanent() {
    use super::{CHECK_FOR_UPDATES, LANGUAGE, THEME};
    let named = [
        (THEME.name(), THEME.reach()),
        (TEXT_SIZE.name(), TEXT_SIZE.reach()),
        (LANGUAGE.name(), LANGUAGE.reach()),
        (CHECK_FOR_UPDATES.name(), CHECK_FOR_UPDATES.reach()),
    ];
    let permanent = [
        ("interface.theme", Reach::EveryLevel),
        ("interface.text_size", Reach::EveryLevel),
        ("interface.language", Reach::UserOnly),
        ("updates.check", Reach::UserOnly),
    ];
    assert_eq!(named, permanent);
    assert_eq!(ALL.len(), permanent.len());
}

#[test]
fn a_text_size_stays_inside_its_limits() {
    for (percent, fits) in [
        (0, false),
        (74, false),
        (75, true),
        (200, true),
        (201, false),
    ] {
        assert_eq!(TextSize::from_percent(percent).is_some(), fits, "{percent}");
    }
}
