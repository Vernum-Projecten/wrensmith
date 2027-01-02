// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

mod levels;
mod shortcuts;
mod text;

use std::path::PathBuf;

use proptest::prelude::{ProptestConfig, any, prop_assert, proptest};
use toml_edit::{DocumentMut, Item, Value};

use super::projects::file_name;
use super::setting::{Check, Layer};
use super::{
    ALL, Kind, Level, ProblemKind, Reach, Setting, Settings, Snap, TEXT_SIZE, TextSize,
    ValueProblem, value,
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

/// A setting that every level may have, which no real one may yet.
const SIZE: Setting<TextSize> = Setting::new(
    "test.size",
    Reach::EveryLevel,
    || TextSize::NORMAL,
    value::read_text_size,
    |size| i64::from(size.percent()).into(),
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
    known.push(&SIZE);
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
        (Level::User, "test.size = 110"),
        (Level::SharedProject, "test.size = 120"),
        (Level::LocalProject, "test.size = 1000"),
    ];
    let size = |files| {
        let settings = settings(files);
        (settings.get(&SIZE).percent(), settings.level(&SIZE))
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
    use super::{
        BAR_NAMES, CARGO, CHECK_FOR_UPDATES, CONTRAST, GIT, LANGUAGE, SHOW, SNAP, TEST_VERSIONS,
        THEME, UP_IS_DOWN,
    };
    let named = [
        (THEME.name(), THEME.reach()),
        (CONTRAST.name(), CONTRAST.reach()),
        (TEXT_SIZE.name(), TEXT_SIZE.reach()),
        (LANGUAGE.name(), LANGUAGE.reach()),
        (BAR_NAMES.name(), BAR_NAMES.reach()),
        (CHECK_FOR_UPDATES.name(), CHECK_FOR_UPDATES.reach()),
        (TEST_VERSIONS.name(), TEST_VERSIONS.reach()),
        (GIT.name(), GIT.reach()),
        (CARGO.name(), CARGO.reach()),
        (SNAP.name(), SNAP.reach()),
        (SHOW.name(), SHOW.reach()),
        (UP_IS_DOWN.name(), UP_IS_DOWN.reach()),
        // The table of the shortcuts, which a project may not have.
        (super::shortcuts::TABLE, Reach::UserOnly),
    ];
    let permanent = [
        ("interface.theme", Reach::UserOnly),
        ("interface.contrast", Reach::UserOnly),
        ("interface.text_size", Reach::UserOnly),
        ("interface.language", Reach::UserOnly),
        ("interface.bar_names", Reach::UserOnly),
        ("updates.check", Reach::UserOnly),
        ("updates.test_versions", Reach::UserOnly),
        ("programs.git", Reach::UserOnly),
        ("programs.cargo", Reach::UserOnly),
        ("view.snap", Reach::UserOnly),
        ("view.show", Reach::UserOnly),
        ("view.up_is_down", Reach::UserOnly),
        ("shortcuts", Reach::UserOnly),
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

/// Files of users have these names. Never change them.
#[test]
fn the_name_of_the_file_of_a_project_is_permanent() {
    for (project, name) in [
        ("/home/ann/My Game", "my-game-d6e09fab3644c562.toml"),
        (r"C:\Users\ann\My Game", "my-game-01efa4f0f00b76d1.toml"),
        (
            "/home/ann/\u{30b2}\u{30fc}\u{30e0}",
            "project-570acdc3de042b01.toml",
        ),
        ("/", "project-8a5edab282632443.toml"),
    ] {
        assert_eq!(file_name(project, None), name, "{project}");
    }
}

#[test]
fn folders_that_no_text_can_tell_apart_have_their_own_files() {
    let one = file_name("/g/\u{fffd}", Some(b"/g/\xff"));
    let other = file_name("/g/\u{fffd}", Some(b"/g/\xfe"));
    assert_ne!(one, other);
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// The name works on every system, whatever the project is called.
    #[test]
    fn the_name_of_a_project_file_is_safe(project in any::<String>(), folder in "(/|\\\\)(CON|nul|a\\.|\\.\\.|[ .:*?<>|]{1,9}|[a-z ]{1,90})") {
        for path in [project.clone(), format!("{project}{folder}")] {
            let name = file_name(&path, None);
            let stem = name.strip_suffix(".toml").expect("our ending");
            let (start, hash) = stem.rsplit_once('-').expect("a hash");
            prop_assert!(hash.len() == 16 && !start.is_empty() && name.len() <= 62);
            prop_assert!(stem.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'));
            prop_assert!(!start.starts_with('-') && !start.ends_with('-'));
        }
    }
}

#[test]
fn a_wrong_part_of_the_steps_costs_only_itself() {
    let read = |text: &str| {
        let text = format!("snap = {text}");
        let file: DocumentMut = text.parse().unwrap();
        value::read_snap(&file["snap"])
    };
    let wanted = Snap {
        is_on: true,
        centimetres: 25,
        ..Snap::default()
    };
    let text = "{ on = true, centimetres = 25, degrees = 0, percent = \"ten\", more = 1 }";
    assert_eq!(read(text), Ok(wanted));
    assert!(read("true").is_err());
}
