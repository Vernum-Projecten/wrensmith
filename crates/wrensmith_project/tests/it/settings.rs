// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files, levels and problems of settings (DSK-13).

use std::fs;
use std::path::PathBuf;
use std::sync::Barrier;
use std::thread;

use proptest::prelude::{ProptestConfig, any, prop, prop_assert, prop_assert_eq, proptest};
use tempfile::TempDir;
use wrensmith_project::settings::{
    CHECK_FOR_UPDATES, CONTRAST, Contrast, LANGUAGE, Language, LanguageTag, Level, Place, Problem,
    ProblemKind, SetError, Settings, SettingsFiles, TEXT_SIZE, THEME, TextSize, Theme,
};
use wrensmith_project::{BrokenReason, Build, ChangeError, Folders, ProjectRoot};

use crate::{Outcome, link, time_is_over, waits_for_another_process};

/// The files that a test writes by hand. Unit tests have those of a project on this computer.
#[derive(Clone, Copy)]
enum At {
    User,
    Shared,
}

struct Setup {
    around: TempDir,
    files: SettingsFiles,
    project: ProjectRoot,
}

impl Setup {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        fs::create_dir_all(around.path().join("app/settings/projects"))?;
        fs::create_dir_all(around.path().join("game"))?;
        let folders = Folders::inside(&around.path().join("app"), Build::Release);
        let project = ProjectRoot::open(around.path().join("game"))?;
        let files = SettingsFiles::new(&folders);
        Ok(Self {
            around,
            files,
            project,
        })
    }

    fn read(&self) -> Settings {
        self.files.read(Some(&self.project))
    }

    fn path(&self, at: At) -> PathBuf {
        match at {
            At::User => self.around.path().join("app/settings/settings.toml"),
            At::Shared => self.around.path().join("game/wrensmith.toml"),
        }
    }

    fn write(&self, at: At, text: &str) -> std::io::Result<()> {
        fs::write(self.path(at), text)
    }

    fn text(&self, at: At) -> std::io::Result<String> {
        fs::read_to_string(self.path(at))
    }

    /// Lists the names in the settings folder of the user.
    fn user_files(&self) -> std::io::Result<Vec<String>> {
        let mut names = fs::read_dir(self.around.path().join("app/settings"))?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }
}

fn size(percent: u16) -> Result<TextSize, &'static str> {
    TextSize::from_percent(percent).ok_or("outside the limits")
}

fn only_problem(settings: &Settings) -> Result<&Problem, String> {
    match settings.problems() {
        [problem] => Ok(problem),
        others => Err(format!("one problem expected: {others:?}")),
    }
}

#[test]
fn without_files_the_defaults_count() -> Outcome {
    let setup = Setup::new()?;
    let settings = setup.read();
    assert_eq!(settings.get(&THEME), Theme::System);
    assert_eq!(settings.get(&TEXT_SIZE), TextSize::NORMAL);
    assert_eq!(settings.get(&LANGUAGE), Language::System);
    assert!(settings.get(&CHECK_FOR_UPDATES));
    assert_eq!(settings.level(&THEME), Level::Default);
    assert!(settings.problems().is_empty());
    assert_eq!(setup.user_files()?, ["projects"]);
    Ok(())
}

/// The format of version 1, as people have it on their computers. Never change this text.
#[test]
fn the_first_version_of_the_file_can_be_read() -> Outcome {
    let setup = Setup::new()?;
    setup.write(
        At::User,
        "version = 1\n\n[interface]\ntheme = \"dark\"\ntext_size = 125\nlanguage = \"pt-BR\"\n\n[updates]\ncheck = false\n",
    )?;
    let settings = setup.read();
    assert!(settings.problems().is_empty());
    assert_eq!(settings.get(&THEME), Theme::Dark);
    assert_eq!(settings.get(&TEXT_SIZE), size(125)?);
    assert_eq!(settings.get(&LANGUAGE).name(), "pt-BR");
    assert!(!settings.get(&CHECK_FOR_UPDATES));
    Ok(())
}

#[test]
fn a_new_file_is_readable_and_has_a_version() -> Outcome {
    let setup = Setup::new()?;
    setup.files.set(Place::User, &THEME, &Theme::Dark)?;
    setup.files.set(Place::User, &TEXT_SIZE, &size(110)?)?;
    let german = LanguageTag::new("de").ok_or("a tag")?;
    let german = Language::Tag(german);
    setup.files.set(Place::User, &LANGUAGE, &german)?;
    setup.files.set(Place::User, &CHECK_FOR_UPDATES, &false)?;
    assert_eq!(
        setup.text(At::User)?,
        "version = 1\n\n[interface]\ntheme = \"dark\"\ntext_size = 110\nlanguage = \"de\"\n\n[updates]\ncheck = false\n",
    );
    Ok(())
}

#[test]
fn comments_order_and_unknown_settings_stay() -> Outcome {
    let setup = Setup::new()?;
    let old = "# Mine\nversion = 1\nfuture = [1, 2] # keep\n\n[updates] # quiet\ncheck = false\n\n# Looks\n[interface]\nsparkle = \"yes\"\n# at night\ntheme = \"dark\"   # my eyes\n\n[later]\na.b = 2026-12-29\n";
    setup.write(At::User, old)?;
    setup.files.set(Place::User, &THEME, &Theme::Light)?;
    let new = setup.text(At::User)?;
    assert_eq!(new, old.replace("\"dark\"", "\"light\""));
    assert!(setup.read().problems().is_empty());
    Ok(())
}

#[test]
fn line_ends_and_the_mark_of_windows_stay() -> Outcome {
    let setup = Setup::new()?;
    let old = "\u{feff}version = 1\r\n# mine\r\n[interface]\r\ntheme = \"dark\"\r\n";
    setup.write(At::User, old)?;
    setup.files.set(Place::User, &TEXT_SIZE, &size(90)?)?;
    let expected = format!("{old}text_size = 90\r\n");
    assert_eq!(setup.text(At::User)?, expected);
    Ok(())
}

#[test]
fn every_way_to_write_a_table_works() -> Outcome {
    for text in [
        "interface = { theme = \"dark\" }\n",
        "interface.theme = \"dark\"\n",
        "[interface]\ntheme = 'dark'\n",
    ] {
        let setup = Setup::new()?;
        setup.write(At::User, text)?;
        assert_eq!(setup.read().get(&THEME), Theme::Dark, "{text}");
        setup.files.set(Place::User, &TEXT_SIZE, &size(90)?)?;
        setup.files.set(Place::User, &THEME, &Theme::Light)?;
        let settings = setup.read();
        assert_eq!(settings.get(&THEME), Theme::Light, "{text}");
        assert_eq!(settings.get(&TEXT_SIZE), size(90)?, "{text}");
    }
    Ok(())
}

#[test]
fn a_problem_says_what_belongs_there_and_not_what_was_found() -> Outcome {
    let setup = Setup::new()?;
    for (text, reason) in [
        (
            "interface.theme = \"hunter2\"",
            "one of: system, light, dark",
        ),
        ("interface.theme = 1", "a text between quotes"),
        (
            "interface.contrast = \"hunter2\"",
            "one of: system, normal, strong",
        ),
        ("interface.contrast = true", "a text between quotes"),
        ("interface.text_size = 74", "from 75 to 200"),
        ("interface.text_size = 1.5", "a whole number"),
        ("interface.language = \"hunter 2\"", "a language tag"),
        ("updates.check = \"hunter2\"", "true or false"),
        ("updates.test_versions = 1", "true or false"),
    ] {
        setup.write(At::User, text)?;
        let settings = setup.read();
        let problem = only_problem(&settings)?;
        let ProblemKind::Value { reason: found, .. } = &problem.kind else {
            return Err(format!("{problem:?}").into());
        };
        assert!(found.to_string().contains(reason), "{text}: {found}");
        assert!(!format!("{problem:?}").contains("hunter"), "{text}");
    }
    // Both settings of the table hear it.
    setup.write(At::User, "updates = \"hunter2\"")?;
    let settings = setup.read();
    assert_eq!(settings.problems().len(), 2);
    for problem in settings.problems() {
        let ProblemKind::Value { reason, .. } = &problem.kind else {
            return Err(format!("{problem:?}").into());
        };
        assert!(reason.to_string().contains("a table"), "{reason}");
        assert!(!format!("{problem:?}").contains("hunter"));
    }
    Ok(())
}

#[test]
fn a_person_can_ask_for_a_strong_contrast() -> Outcome {
    let setup = Setup::new()?;
    assert_eq!(setup.read().get(&CONTRAST), Contrast::System);
    // What a person chose before there was "system" keeps its meaning.
    setup.write(At::User, "interface.contrast = \"normal\"")?;
    assert_eq!(setup.read().get(&CONTRAST), Contrast::Normal);
    setup.files.set(Place::User, &CONTRAST, &Contrast::Strong)?;
    let settings = setup.read();
    assert_eq!(settings.get(&CONTRAST), Contrast::Strong);
    assert_eq!(settings.level(&CONTRAST), Level::User);
    assert!(setup.text(At::User)?.contains("contrast = \"strong\""));
    Ok(())
}

#[test]
fn a_broken_file_is_reported_and_kept_when_a_new_one_is_written() -> Outcome {
    let setup = Setup::new()?;
    for (number, broken) in [(1, "theme = \n"), (2, "[interface\n")] {
        setup.write(At::User, broken)?;
        let settings = setup.read();
        assert_eq!(settings.get(&THEME), Theme::System);
        let problem = only_problem(&settings)?;
        let reported = matches!(
            problem.kind,
            ProblemKind::Broken(BrokenReason::Syntax { line: 1, .. })
        );
        assert!(reported, "{problem:?}");
        assert_eq!(setup.text(At::User)?, broken);

        let changed = setup.files.set(Place::User, &THEME, &Theme::Dark)?;
        let aside = changed.set_aside.ok_or("not set aside")?;
        assert!(aside.ends_with(format!("settings.broken-{number}.toml")));
        assert_eq!(fs::read_to_string(aside)?, broken);
        assert_eq!(setup.read().get(&THEME), Theme::Dark);
    }
    let first = setup
        .around
        .path()
        .join("app/settings/settings.broken-1.toml");
    assert_eq!(fs::read_to_string(first)?, "theme = \n");
    Ok(())
}

/// A conflict in a merge makes the file broken for a while, and only a person can solve it.
#[test]
fn a_broken_file_of_the_shared_project_is_left_alone() -> Outcome {
    let setup = Setup::new()?;
    let place = Place::SharedProject(&setup.project);
    let conflict = "<<<<<<< HEAD\nversion = 1\n=======\n>>>>>>> other\n";
    setup.write(At::Shared, conflict)?;
    assert_eq!(setup.read().problems().len(), 1);
    let refused = setup.files.reset(place, &THEME);
    let broken = matches!(refused, Err(SetError::Change(ChangeError::Broken { .. })));
    assert!(broken);
    assert_eq!(setup.text(At::Shared)?, conflict);
    assert!(
        !setup
            .around
            .path()
            .join("game/wrensmith.broken-1.toml")
            .exists()
    );
    Ok(())
}

/// A downloaded project must not make us write to a file elsewhere (threat T-10).
#[test]
fn a_link_out_of_the_project_is_refused() -> Outcome {
    let setup = Setup::new()?;
    let outside = setup.around.path().join("elsewhere.toml");
    let text = "[settings.interface]\ntheme = \"dark\"\n";
    fs::write(&outside, text)?;
    link(&outside, &setup.path(At::Shared))?;
    let settings = setup.read();
    assert_eq!(settings.get(&THEME), Theme::System);
    let kind = &only_problem(&settings)?.kind;
    assert!(matches!(kind, ProblemKind::Path(_)));
    let place = Place::SharedProject(&setup.project);
    let refused = setup.files.reset(place, &THEME);
    assert!(matches!(refused, Err(SetError::Path(_))));
    assert_eq!(fs::read_to_string(&outside)?, text);
    Ok(())
}

#[test]
fn a_link_of_the_user_stays_and_a_broken_copy_stands_beside_it() -> Outcome {
    let setup = Setup::new()?;
    let dotfile = setup.around.path().join("dotfile.toml");
    fs::write(&dotfile, "broken")?;
    let path = setup.path(At::User);
    link(&dotfile, &path)?;
    let changed = setup.files.set(Place::User, &THEME, &Theme::Dark)?;
    assert!(fs::symlink_metadata(&path)?.is_symlink());
    assert!(fs::read_to_string(&dotfile)?.contains("dark"));
    let aside = changed.set_aside.ok_or("not set aside")?;
    assert_eq!(aside.parent(), path.parent());
    Ok(())
}

#[test]
fn changes_at_the_same_moment_do_not_lose_each_other() -> Outcome {
    let setup = Setup::new()?;
    let ready = Barrier::new(4);
    for _ in 0..10 {
        fs::write(setup.path(At::User), "# mine\n")?;
        thread::scope(|scope| {
            scope.spawn(|| {
                ready.wait();
                setup.files.set(Place::User, &THEME, &Theme::Dark).unwrap();
            });
            scope.spawn(|| {
                ready.wait();
                let size = TextSize::LARGEST;
                setup.files.set(Place::User, &TEXT_SIZE, &size).unwrap();
            });
            scope.spawn(|| {
                ready.wait();
                let check = &CHECK_FOR_UPDATES;
                setup.files.set(Place::User, check, &false).unwrap();
            });
            ready.wait();
        });
        let settings = setup.read();
        assert_eq!(settings.get(&THEME), Theme::Dark);
        assert_eq!(settings.get(&TEXT_SIZE), TextSize::LARGEST);
        assert!(!settings.get(&CHECK_FOR_UPDATES));
        assert!(setup.text(At::User)?.starts_with("# mine\n"));
    }
    Ok(())
}

#[test]
fn without_a_project_only_the_user_counts() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = SettingsFiles::new(&Folders::inside(around.path(), Build::Release));
    files.reset(Place::User, &THEME)?;
    assert!(!around.path().join("settings").exists());
    assert_eq!(files.projects()?, Vec::new());
    assert_eq!(files.read(None).get(&THEME), Theme::System);
    Ok(())
}

#[test]
fn two_values_for_the_same_file_do_not_lose_a_change() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let ready = Barrier::new(2);
    let (one, other) = (SettingsFiles::new(&folders), SettingsFiles::new(&folders));
    for round in 0..60 {
        one.reset(Place::User, &THEME)?;
        one.reset(Place::User, &CHECK_FOR_UPDATES)?;
        thread::scope(|scope| {
            scope.spawn(|| {
                ready.wait();
                one.set(Place::User, &THEME, &Theme::Dark).unwrap();
            });
            scope.spawn(|| {
                ready.wait();
                let check = &CHECK_FOR_UPDATES;
                other.set(Place::User, check, &false).unwrap();
            });
        });
        let settings = one.read(None);
        assert_eq!(settings.get(&THEME), Theme::Dark, "round {round}");
        assert!(!settings.get(&CHECK_FOR_UPDATES), "round {round}");
    }
    Ok(())
}

#[test]
fn a_change_waits_for_the_one_of_another_process() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let files = SettingsFiles::new(&folders);
    waits_for_another_process(around.path(), || {
        files.set(Place::User, &THEME, &Theme::Dark).unwrap();
    })?;
    assert_eq!(files.read(None).get(&THEME), Theme::Dark);
    Ok(())
}

#[test]
fn a_name_in_the_way_is_not_thrown_away() -> Outcome {
    let setup = Setup::new()?;
    setup.write(At::User, "interface = \"mine\"\n")?;
    let refused = setup.files.set(Place::User, &THEME, &Theme::Dark);
    let not_a_table = matches!(
        refused,
        Err(SetError::Change(ChangeError::NotATable { .. }))
    );
    assert!(not_a_table);
    assert_eq!(setup.text(At::User)?, "interface = \"mine\"\n");
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: 64, ..ProptestConfig::default() })]

    /// Whatever stands in the file, reading gives settings, and a change loses no text.
    #[test]
    fn no_text_breaks_the_settings(
        lines in prop::collection::vec(prop::sample::select(vec![
            "version = 1", "version = 0", "version = 7", "[interface]", "interface = 1", "[updates]", "theme = \"dark\"",
            "theme = 3", "text_size = 110", "text_size = -1", "check = false", "x = [", "# note", "\u{feff}", "a.b = 1", "[[interface]]", "\r",
        ]), 0..7),
        tail in any::<String>(),
    ) {
        if time_is_over() {
            return Ok(());
        }
        let setup = Setup::new().expect("a temporary folder");
        let text = format!("{}\n{tail}", lines.join("\n"));
        setup.write(At::User, &text).expect("a file");
        let settings = setup.read();
        prop_assert!((75..=200).contains(&settings.get(&TEXT_SIZE).percent()));
        if let Ok(changed) = setup.files.set(Place::User, &THEME, &Theme::Dark) {
                prop_assert_eq!(setup.read().get(&THEME), Theme::Dark);
                if let Some(aside) = changed.set_aside {
                    prop_assert_eq!(fs::read_to_string(aside).expect("a copy"), text);
                }
            } else {
                prop_assert_eq!(setup.text(At::User).expect("the file"), text);
                prop_assert_eq!(setup.user_files().expect("a folder").len(), 2);
            }
    }

}

/// What is written is what is read.
#[test]
fn every_text_size_survives_the_file() -> Outcome {
    let setup = Setup::new()?;
    for percent in 75..=200 {
        let size = TextSize::from_percent(percent).ok_or("inside the limits")?;
        setup.files.set(Place::User, &TEXT_SIZE, &size)?;
        assert_eq!(setup.read().get(&TEXT_SIZE), size);
    }
    Ok(())
}

#[test]
fn another_wrong_value_is_another_problem() -> Outcome {
    let setup = Setup::new()?;
    let mark = |text: &str| -> Result<_, Box<dyn std::error::Error>> {
        setup.write(At::User, text)?;
        let settings = setup.read();
        match settings.problems().first().map(|problem| &problem.kind) {
            Some(ProblemKind::Value { mark, .. }) => Ok(*mark),
            other => Err(format!("{other:?}").into()),
        }
    };
    let purple = mark("interface.theme = \"purple\"")?;
    assert_eq!(
        purple,
        mark("[interface]\ntheme =  \"purple\" # mine\nother = 1\n")?
    );
    assert_ne!(purple, mark("interface.theme = \"pink\"")?);
    assert_ne!(mark("interface = 1")?, mark("interface = 2")?);
    Ok(())
}
