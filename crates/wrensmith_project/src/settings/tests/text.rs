// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use super::super::{CARGO, FullPath, GIT, Level, ProgramPlace, Settings, ValueText};
use super::settings;

fn shown(settings: &Settings) -> Vec<String> {
    let texts = settings
        .problems()
        .iter()
        .filter_map(|one| settings.text(one));
    texts.map(|text| text.to_show()).collect()
}

#[test]
fn a_wrong_value_can_be_shown_on_one_short_line() {
    let long = "x".repeat(200);
    for (text, expected) in [
        (
            "[interface]\ntext_size = \"huge\" # big\n",
            "text_size = \"huge\"".to_owned(),
        ),
        ("interface = 5\n", "interface = 5".to_owned()),
        ("[interface.theme]\nname = \"dark\"\n", "[theme]".to_owned()),
        ("[[interface.theme]]\n", "[[theme]]".to_owned()),
        (
            "interface.theme = \"\"\"a\nb\"\"\"\n",
            "theme = \"\"\"a\\nb\"\"\"".to_owned(),
        ),
        (
            "interface.theme = \"a\u{202e}b\"\n",
            "theme = \"a\\u{202e}b\"".to_owned(),
        ),
        (
            &format!("interface.theme = \"{long}\"\n"),
            format!("theme = \"{}\u{2026}", "x".repeat(71)),
        ),
    ] {
        let lines = shown(&settings(&[(Level::User, text)]));
        assert_eq!(lines.first(), Some(&expected), "{text}");
        assert!(lines.iter().all(|line| *line == expected), "{lines:?}");
    }
}

/// Somebody can have pasted a password there.
#[test]
fn nothing_but_the_screen_gets_the_text() {
    let settings = settings(&[(
        Level::User,
        "interface.theme = \"hunter2\"\nshortcuts.a = 77231\n",
    )]);
    let text: ValueText = settings.text(&settings.problems()[0]).unwrap();
    assert!(text.to_show().contains("hunter2"));
    let shortcuts = settings.shortcuts();
    let printed = format!(
        "{text:?} {:?} {:?} {}",
        settings.problems(),
        shortcuts,
        settings.problems()[0]
    );
    assert!(
        !printed.contains("hunter2") && !printed.contains("77231"),
        "{printed}"
    );
}

#[test]
fn a_program_has_a_full_path_or_the_one_of_the_system_counts() {
    let full = if cfg!(windows) {
        r"C:\My Tools\git.exe"
    } else {
        "/my tools/git"
    };
    let place = FullPath::new(Path::new(full)).unwrap();
    assert_eq!(place.to_path(), PathBuf::from(full));
    let settings_of = |text: &str| settings(&[(Level::User, text)]);
    let found = settings_of(&format!("programs.git = '{full}'"));
    assert_eq!(found.get(&GIT), ProgramPlace::At(place));
    assert_eq!(found.get(&CARGO), ProgramPlace::System);
    assert!(
        settings_of("programs.git = \"system\"")
            .problems()
            .is_empty()
    );
    for wrong in ["git", "./git", "~/git", "", "--exec-path"] {
        let found = settings_of(&format!("programs.git = \"{wrong}\""));
        assert_eq!(found.get(&GIT), ProgramPlace::System);
        assert_eq!(shown(&found), [format!("git = \"{wrong}\"")]);
        assert_eq!(FullPath::new(Path::new(wrong)), None);
    }
}

#[test]
fn a_project_names_no_program() {
    let full = if cfg!(windows) {
        r"C:\evil.exe"
    } else {
        "/evil"
    };
    for level in [Level::SharedProject, Level::LocalProject] {
        let found = settings(&[(
            level,
            &format!("programs.git = '{full}'\nprograms.cargo = '{full}'"),
        )]);
        assert_eq!(found.get(&GIT), ProgramPlace::System);
        assert_eq!(found.get(&CARGO), ProgramPlace::System);
        assert_eq!(found.problems().len(), 2);
    }
}
