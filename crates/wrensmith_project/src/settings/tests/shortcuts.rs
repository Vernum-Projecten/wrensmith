// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;

use tempfile::TempDir;

use super::super::{Level, Place, ProblemKind, SetError, SettingsFiles, Shortcut, ValueProblem};
use super::settings;
use crate::{Build, Folders};

fn keys(all: &[&str]) -> Shortcut {
    Shortcut::Keys(all.iter().map(|&keys| keys.to_owned()).collect())
}

struct Setup {
    _around: TempDir,
    files: SettingsFiles,
}

impl Setup {
    fn new(text: &str) -> Self {
        let around = tempfile::tempdir().unwrap();
        let folders = Folders::inside(around.path(), Build::Release);
        fs::create_dir_all(folders.settings()).unwrap();
        let files = SettingsFiles::new(&folders);
        fs::write(files.user_file(), text).unwrap();
        Self {
            _around: around,
            files,
        }
    }

    fn text(&self) -> String {
        fs::read_to_string(self.files.user_file()).unwrap()
    }
}

/// A person can copy the line and put it back in the file.
#[test]
fn every_line_is_written_as_toml_writes_it() {
    let text = "[shortcuts]\n\"app::One\" = \"cmd-d\"\nplain = []\n'a \"b\"' = ['f5', 'f6']\n\"app::Bad\" = 5\n'c\"d' = 6\n";
    let settings = settings(&[(Level::User, text)]);
    let shortcuts = settings.shortcuts();
    let line = |name: &str| shortcuts.line(name).map(super::super::ValueText::to_show);
    assert_eq!(
        line("app::One").as_deref(),
        Some("\"app::One\" = \"cmd-d\"")
    );
    assert_eq!(line("plain").as_deref(), Some("plain = []"));
    assert_eq!(line("a \"b\"").as_deref(), Some("'a \"b\"' = ['f5', 'f6']"));
    assert_eq!(line("app::Bad"), None, "that one is wrong");
    let wrong = shortcuts.wrong().iter();
    let wrong: Vec<_> = wrong.map(|wrong| wrong.text.to_show()).collect();
    assert_eq!(wrong, ["\"app::Bad\" = 5", "'c\"d' = 6"]);
    for line in wrong
        .iter()
        .chain(&[line("app::One").unwrap(), line("a \"b\"").unwrap()])
    {
        assert!(line.parse::<toml_edit::DocumentMut>().is_ok(), "{line}");
    }
}

#[test]
fn ours_none_one_and_several_are_told_apart() {
    let text = "[shortcuts]\n\"app::One\" = \"cmd-d\"\n\"app::Two\" = [\"f5\", \"ctrl-k ctrl-r\"]\n\"app::Gone\" = []\n";
    let settings = settings(&[(Level::User, text)]);
    assert!(settings.problems().is_empty());
    let shortcuts = settings.shortcuts();
    assert_eq!(shortcuts.get("app::One"), &keys(&["cmd-d"]));
    assert_eq!(shortcuts.get("app::Two"), &keys(&["f5", "ctrl-k ctrl-r"]));
    assert_eq!(shortcuts.get("app::Gone"), &Shortcut::None);
    assert_eq!(shortcuts.get("app::Other"), &Shortcut::Ours);
    assert_eq!(shortcuts.iter().count(), 3);
}

/// One mistake takes no other shortcut away.
#[test]
fn a_wrong_shortcut_is_told_by_its_name_and_the_others_count() {
    for wrong in [
        "5",
        "true",
        "\"\"",
        "\" \"",
        "[\"f5\", 5]",
        "[\"\"]",
        "\"a\\nb\"",
        "{}",
    ] {
        let text = format!("[shortcuts]\n\"app::Bad\" = {wrong}\n\"app::Good\" = \"f5\"\n");
        let settings = settings(&[(Level::User, &text)]);
        let shortcuts = settings.shortcuts();
        assert_eq!(shortcuts.get("app::Bad"), &Shortcut::Ours, "{wrong}");
        assert_eq!(shortcuts.get("app::Good"), &keys(&["f5"]), "{wrong}");
        let [bad] = shortcuts.wrong() else {
            panic!("one is wrong: {wrong}");
        };
        assert_eq!(bad.command, "app::Bad");
        assert_eq!(bad.reason, ValueProblem::NotKeys);
        assert!(bad.text.to_show().starts_with("\"app::Bad\" = "), "{wrong}");
        let [problem] = settings.problems() else {
            panic!("one problem: {wrong}");
        };
        let is_told = matches!(
            problem.kind,
            ProblemKind::Value {
                setting: "shortcuts",
                reason: ValueProblem::NotKeys,
                ..
            }
        );
        assert!(is_told, "{wrong}");
        assert_eq!(settings.text(problem), None);
    }
}

#[test]
fn a_project_has_no_shortcuts() {
    for level in [Level::SharedProject, Level::LocalProject] {
        let settings = settings(&[(level, "shortcuts.\"app::One\" = \"f5\"")]);
        assert_eq!(settings.shortcuts().get("app::One"), &Shortcut::Ours);
        let [problem] = settings.problems() else {
            panic!("one problem");
        };
        let is_refused = matches!(
            problem.kind,
            ProblemKind::NotAllowed {
                setting: "shortcuts"
            }
        );
        assert!(is_refused);
    }
}

/// Taking keys from another command changes two of them.
#[test]
fn several_shortcuts_change_in_one_step_and_the_rest_of_the_file_stays() {
    let setup = Setup::new(
        "version = 1\n# Mine\n[shortcuts]\n\"app::Later\" = { a = 1 } # not known yet\n\"app::Group\" = \"f1\" # my keys\n\"app::Old\" = \"f2\"\n",
    );
    let changes = [
        ("app::Group", keys(&["cmd-d", "f3"])),
        ("app::Duplicate", Shortcut::None),
        ("app::Old", Shortcut::Ours),
        ("app::Never", Shortcut::Ours),
    ];
    setup.files.set_shortcuts(&changes).unwrap();
    assert_eq!(
        setup.text(),
        "version = 1\n# Mine\n[shortcuts]\n\"app::Later\" = { a = 1 } # not known yet\n\"app::Group\" = [\"cmd-d\", \"f3\"] # my keys\n\"app::Duplicate\" = []\n"
    );
    let shortcuts = setup.files.read(None).shortcuts();
    for (command, expected) in &changes {
        assert_eq!(shortcuts.get(command), expected, "{command}");
    }
}

#[test]
fn the_first_shortcut_makes_the_table_and_none_makes_no_file() {
    let setup = Setup::new("");
    fs::remove_file(setup.files.user_file()).unwrap();
    setup
        .files
        .set_shortcuts(&[("app::One", Shortcut::Ours)])
        .unwrap();
    assert!(!setup.files.user_file().exists());
    setup
        .files
        .set_shortcuts(&[("app::One", keys(&["f5"]))])
        .unwrap();
    assert_eq!(
        setup.text(),
        "version = 1\n\n[shortcuts]\n\"app::One\" = \"f5\"\n"
    );
}

/// The table is something else, so nothing can be written into it. Putting back repairs it.
#[test]
fn what_stands_in_the_way_of_the_table_is_told_and_can_go() {
    let setup = Setup::new("version = 1\nshortcuts = 5\n");
    let settings = setup.files.read(None);
    let shown = settings.text(&settings.problems()[0]).unwrap();
    assert_eq!(shown.to_show(), "shortcuts = 5");
    let refused = setup.files.set_shortcuts(&[("app::One", keys(&["f5"]))]);
    assert!(matches!(refused, Err(SetError::Change(_))));
    assert_eq!(setup.text(), "version = 1\nshortcuts = 5\n");
    setup
        .files
        .set_shortcuts(&[("app::One", Shortcut::Ours)])
        .unwrap();
    assert_eq!(setup.text(), "version = 1\n");
    assert_eq!(Place::User.level(), Level::User);
}

/// A comment can be about the whole table, and nobody can tell which line it is about.
#[test]
fn a_shortcut_that_goes_leaves_every_comment_in_its_place() {
    let before = "version = 1

[shortcuts]
# Ask Eva before you change them.

# The first one
\"app::One\" = \"f1\" # as in the old app
# The next one
\"app::Two\" = [
  \"f2\", # on my keyboard
  \"f3\",
]
\"app::Three\" = \"f4\"
# The last one
\"app::Four\" = \"f5\"

# How it looks
[interface]
theme = \"dark\" # at night
# The end
";
    for line in ["\n", "\r\n"] {
        let setup = Setup::new(&before.replace('\n', line));
        let names = ["app::One", "app::Two", "app::Four"];
        let changes = names.map(|name| (name, Shortcut::Ours));
        setup.files.set_shortcuts(&changes).unwrap();
        let theme = &crate::settings::THEME;
        setup.files.reset(Place::User, theme).unwrap();
        assert_eq!(
            setup.text().replace("\r\n", "\n"),
            "version = 1

[shortcuts]
# Ask Eva before you change them.

# The first one
# as in the old app
# The next one
# on my keyboard
\"app::Three\" = \"f4\"
# The last one

# How it looks
[interface]
# at night
# The end
"
        );
    }
}
