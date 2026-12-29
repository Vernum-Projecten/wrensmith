// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files, levels and problems of settings (DSK-13).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::thread;

use proptest::prelude::{ProptestConfig, any, prop, prop_assert, prop_assert_eq, proptest};
use tempfile::TempDir;
use wrensmith_project::settings::{
    CHECK_FOR_UPDATES, Kind, LANGUAGE, Language, LanguageTag, Level, Problem, ProblemKind,
    SetError, Settings, SettingsFiles, TEXT_SIZE, THEME, TextSize, Theme, ValueProblem,
};
use wrensmith_project::{BrokenReason, Build, ChangeError, Folders, ProjectRoot};

use crate::{Outcome, link};

struct Place {
    around: TempDir,
    files: SettingsFiles,
}

impl Place {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        fs::create_dir_all(around.path().join("app/settings"))?;
        fs::create_dir_all(around.path().join("game/.wrensmith"))?;
        let folders = Folders::inside(&around.path().join("app"), Build::Release);
        let project = ProjectRoot::open(around.path().join("game"))?;
        let files = SettingsFiles::new(&folders).with_project(project);
        Ok(Self { around, files })
    }

    fn path(&self, level: Level) -> PathBuf {
        self.around.path().join(match level {
            Level::Default | Level::User => "app/settings/settings.toml",
            Level::SharedProject => "game/wrensmith.toml",
            Level::LocalProject => "game/.wrensmith/settings.toml",
        })
    }

    fn write(&self, level: Level, text: &str) -> std::io::Result<()> {
        fs::write(self.path(level), text)
    }

    fn text(&self, level: Level) -> std::io::Result<String> {
        fs::read_to_string(self.path(level))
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
    let place = Place::new()?;
    let settings = place.files.read();
    assert_eq!(settings.get(&THEME), Theme::System);
    assert_eq!(settings.get(&TEXT_SIZE), TextSize::NORMAL);
    assert_eq!(settings.get(&LANGUAGE), Language::System);
    assert!(settings.get(&CHECK_FOR_UPDATES));
    assert_eq!(settings.level(&THEME), Level::Default);
    assert!(settings.problems().is_empty());
    assert_eq!(beside(&place.path(Level::User)), 0);
    Ok(())
}

/// The format of version 1, as people have it on their computers. Never change this text.
#[test]
fn the_first_version_of_the_file_can_be_read() -> Outcome {
    let place = Place::new()?;
    place.write(
        Level::User,
        "version = 1\n\n[interface]\ntheme = \"dark\"\ntext_size = 125\nlanguage = \"pt-BR\"\n\n[updates]\ncheck = false\n",
    )?;
    let settings = place.files.read();
    assert!(settings.problems().is_empty());
    assert_eq!(settings.get(&THEME), Theme::Dark);
    assert_eq!(settings.get(&TEXT_SIZE), size(125)?);
    assert_eq!(settings.get(&LANGUAGE).name(), "pt-BR");
    assert!(!settings.get(&CHECK_FOR_UPDATES));
    Ok(())
}

#[test]
fn a_new_file_is_readable_and_has_a_version() -> Outcome {
    let place = Place::new()?;
    place.files.set(Level::User, &THEME, &Theme::Dark)?;
    place.files.set(Level::User, &TEXT_SIZE, &size(110)?)?;
    let german = LanguageTag::new("de").ok_or("a tag")?;
    let german = Language::Tag(german);
    place.files.set(Level::User, &LANGUAGE, &german)?;
    place.files.set(Level::User, &CHECK_FOR_UPDATES, &false)?;
    assert_eq!(
        place.text(Level::User)?,
        "version = 1\n\n[interface]\ntheme = \"dark\"\ntext_size = 110\nlanguage = \"de\"\n\n[updates]\ncheck = false\n",
    );
    Ok(())
}

#[test]
fn each_level_wins_over_the_ones_before_it() -> Outcome {
    let place = Place::new()?;
    for (level, percent) in [
        (Level::User, 110),
        (Level::SharedProject, 120),
        (Level::LocalProject, 130),
    ] {
        place.files.set(level, &TEXT_SIZE, &size(percent)?)?;
        let settings = place.files.read();
        assert_eq!(settings.get(&TEXT_SIZE), size(percent)?);
        assert_eq!(settings.level(&TEXT_SIZE), level);
    }
    place.files.reset(Level::LocalProject, &TEXT_SIZE)?;
    place.files.reset(Level::SharedProject, &TEXT_SIZE)?;
    let settings = place.files.read();
    assert_eq!(settings.level(&TEXT_SIZE), Level::User);
    Ok(())
}

#[test]
fn shared_settings_stand_in_their_table_beside_the_rest() -> Outcome {
    let place = Place::new()?;
    place.write(
        Level::SharedProject,
        "# Our game\nversion = 1\nbevy = \"0.20\"\n\n[window]\ntitle = \"Game\"\n",
    )?;
    let level = Level::SharedProject;
    place.files.set(level, &THEME, &Theme::Light)?;
    assert_eq!(
        place.text(level)?,
        "# Our game\nversion = 1\nbevy = \"0.20\"\n\n[window]\ntitle = \"Game\"\n\n[settings.interface]\ntheme = \"light\"\n",
    );
    assert_eq!(place.files.read().get(&THEME), Theme::Light);
    // The same names outside the table are something else.
    place.write(level, "interface.theme = \"dark\"\n")?;
    assert_eq!(place.files.read().get(&THEME), Theme::System);
    Ok(())
}

#[test]
fn comments_order_and_unknown_settings_stay() -> Outcome {
    let place = Place::new()?;
    let old = "# Mine\nversion = 1\nfuture = [1, 2] # keep\n\n[updates] # quiet\ncheck = false\n\n# Looks\n[interface]\nsparkle = \"yes\"\n# at night\ntheme = \"dark\"   # my eyes\n\n[later]\na.b = 2026-12-29\n";
    place.write(Level::User, old)?;
    place.files.set(Level::User, &THEME, &Theme::Light)?;
    let new = place.text(Level::User)?;
    assert_eq!(new, old.replace("\"dark\"", "\"light\""));
    assert!(place.files.read().problems().is_empty());
    Ok(())
}

#[test]
fn line_ends_and_the_mark_of_windows_stay() -> Outcome {
    let place = Place::new()?;
    let old = "\u{feff}version = 1\r\n# mine\r\n[interface]\r\ntheme = \"dark\"\r\n";
    place.write(Level::User, old)?;
    place.files.set(Level::User, &TEXT_SIZE, &size(90)?)?;
    let expected = format!("{old}text_size = 90\r\n");
    assert_eq!(place.text(Level::User)?, expected);
    Ok(())
}

#[test]
fn every_way_to_write_a_table_works() -> Outcome {
    for text in [
        "interface = { theme = \"dark\" }\n",
        "interface.theme = \"dark\"\n",
        "[interface]\ntheme = 'dark'\n",
    ] {
        let place = Place::new()?;
        place.write(Level::User, text)?;
        assert_eq!(place.files.read().get(&THEME), Theme::Dark, "{text}");
        place.files.set(Level::User, &TEXT_SIZE, &size(90)?)?;
        place.files.set(Level::User, &THEME, &Theme::Light)?;
        let settings = place.files.read();
        assert_eq!(settings.get(&THEME), Theme::Light, "{text}");
        assert_eq!(settings.get(&TEXT_SIZE), size(90)?, "{text}");
    }
    Ok(())
}

#[test]
fn one_wrong_value_leaves_the_others_and_falls_back() -> Outcome {
    let place = Place::new()?;
    place.write(
        Level::User,
        "[interface]\ntext_size = 110\ntheme = \"dark\"\n",
    )?;
    place.write(
        Level::LocalProject,
        "[interface]\ntext_size = \"big\"\ntheme = \"light\"\n",
    )?;
    let settings = place.files.read();
    assert_eq!(settings.get(&TEXT_SIZE), size(110)?);
    assert_eq!(settings.level(&TEXT_SIZE), Level::User);
    assert_eq!(settings.get(&THEME), Theme::Light);
    let problem = only_problem(&settings)?;
    assert_eq!(problem.level, Level::LocalProject);
    assert!(problem.file.ends_with(".wrensmith/settings.toml"));
    let reported = matches!(
        problem.kind,
        ProblemKind::Value {
            setting: "interface.text_size",
            reason: ValueProblem::WrongKind(Kind::WholeNumber),
        }
    );
    assert!(reported, "{problem:?}");
    Ok(())
}

#[test]
fn a_problem_says_what_belongs_there_and_not_what_was_found() -> Outcome {
    let place = Place::new()?;
    for (text, reason) in [
        (
            "interface.theme = \"hunter2\"",
            "one of: system, light, dark",
        ),
        ("interface.theme = 1", "a text between quotes"),
        ("interface.text_size = 74", "from 75 to 200"),
        ("interface.text_size = 1.5", "a whole number"),
        ("interface.language = \"hunter 2\"", "a language tag"),
        ("updates.check = \"hunter2\"", "true or false"),
        ("updates = \"hunter2\"", "a table"),
    ] {
        place.write(Level::User, text)?;
        let settings = place.files.read();
        let problem = only_problem(&settings)?;
        let ProblemKind::Value { reason: found, .. } = &problem.kind else {
            return Err(format!("{problem:?}").into());
        };
        assert!(found.to_string().contains(reason), "{text}: {found}");
        assert!(!format!("{problem:?}").contains("hunter"), "{text}");
    }
    Ok(())
}

#[test]
fn a_project_cannot_turn_off_updates_or_change_the_language() -> Outcome {
    let place = Place::new()?;
    place.write(
        Level::SharedProject,
        "[settings]\nupdates.check = false\ninterface.language = \"xx\"\n",
    )?;
    let settings = place.files.read();
    assert!(settings.get(&CHECK_FOR_UPDATES));
    assert_eq!(settings.get(&LANGUAGE), Language::System);
    let not_allowed = settings
        .problems()
        .iter()
        .filter(|problem| matches!(problem.kind, ProblemKind::NotAllowed { .. }));
    assert_eq!(not_allowed.count(), 2);

    for level in [Level::Default, Level::SharedProject, Level::LocalProject] {
        let refused = place.files.set(level, &CHECK_FOR_UPDATES, &false);
        assert!(matches!(refused, Err(SetError::NotAllowed { .. })));
    }
    // Repairing the file is possible.
    let level = Level::SharedProject;
    place.files.reset(level, &CHECK_FOR_UPDATES)?;
    assert_eq!(place.files.read().problems().len(), 1);
    Ok(())
}

#[test]
fn a_broken_file_is_reported_and_kept_when_a_new_one_is_written() -> Outcome {
    let place = Place::new()?;
    for (number, broken) in [(1, "theme = \n"), (2, "[interface\n")] {
        place.write(Level::User, broken)?;
        let settings = place.files.read();
        assert_eq!(settings.get(&THEME), Theme::System);
        let problem = only_problem(&settings)?;
        let reported = matches!(
            problem.kind,
            ProblemKind::Broken(BrokenReason::Syntax { line: 1, .. })
        );
        assert!(reported, "{problem:?}");
        assert_eq!(place.text(Level::User)?, broken);

        let changed = place.files.set(Level::User, &THEME, &Theme::Dark)?;
        let aside = changed.set_aside.ok_or("not set aside")?;
        assert!(aside.ends_with(format!("settings.broken-{number}.toml")));
        assert_eq!(fs::read_to_string(aside)?, broken);
        assert_eq!(place.files.read().get(&THEME), Theme::Dark);
    }
    let first = place
        .around
        .path()
        .join("app/settings/settings.broken-1.toml");
    assert_eq!(fs::read_to_string(first)?, "theme = \n");
    Ok(())
}

/// A conflict in a merge makes the file broken for a while, and only a person can solve it.
#[test]
fn a_broken_file_of_the_shared_project_is_left_alone() -> Outcome {
    let place = Place::new()?;
    let level = Level::SharedProject;
    let conflict = "<<<<<<< HEAD\nversion = 1\n=======\n>>>>>>> other\n";
    place.write(level, conflict)?;
    assert_eq!(place.files.read().problems().len(), 1);
    let refused = place.files.set(level, &THEME, &Theme::Dark);
    let broken = matches!(refused, Err(SetError::Change(ChangeError::Broken { .. })));
    assert!(broken);
    assert_eq!(place.text(level)?, conflict);
    assert!(
        !place
            .around
            .path()
            .join("game/wrensmith.broken-1.toml")
            .exists()
    );
    Ok(())
}

#[test]
fn a_file_of_a_newer_version_is_never_written() -> Outcome {
    let place = Place::new()?;
    for level in [Level::User, Level::SharedProject, Level::LocalProject] {
        let text =
            "version = 2\n[interface]\ntheme = \"dark\"\n[settings.interface]\ntheme = \"dark\"\n";
        place.write(level, text)?;
        let settings = place.files.read();
        assert_eq!(settings.get(&THEME), Theme::System);
        let problem = settings.problems().last().ok_or("no problem")?;
        assert!(matches!(problem.kind, ProblemKind::Newer(2)));
        let refused = place.files.set(level, &THEME, &Theme::Light);
        let newer = matches!(
            refused,
            Err(SetError::Change(ChangeError::Newer {
                found: 2,
                known: 1,
                ..
            }))
        );
        assert!(newer);
        assert_eq!(place.text(level)?, text);
    }
    assert_eq!(place.user_files()?, ["settings.toml"]);
    Ok(())
}

/// A downloaded project must not make us write to a file elsewhere (threat T-10).
#[test]
fn a_link_out_of_the_project_is_refused() -> Outcome {
    let place = Place::new()?;
    let outside = place.around.path().join("elsewhere.toml");
    fs::write(&outside, "[interface]\ntheme = \"dark\"\n")?;
    link(&outside, &place.path(Level::LocalProject))?;
    let settings = place.files.read();
    assert_eq!(settings.get(&THEME), Theme::System);
    let kind = &only_problem(&settings)?.kind;
    assert!(matches!(kind, ProblemKind::Path(_)));
    let refused = place.files.set(Level::LocalProject, &THEME, &Theme::Light);
    assert!(matches!(refused, Err(SetError::Path(_))));
    assert_eq!(
        fs::read_to_string(&outside)?,
        "[interface]\ntheme = \"dark\"\n"
    );
    Ok(())
}

#[test]
fn a_link_of_the_user_stays_and_a_broken_copy_stands_beside_it() -> Outcome {
    let place = Place::new()?;
    let dotfile = place.around.path().join("dotfile.toml");
    fs::write(&dotfile, "broken")?;
    let path = place.path(Level::User);
    link(&dotfile, &path)?;
    let changed = place.files.set(Level::User, &THEME, &Theme::Dark)?;
    assert!(fs::symlink_metadata(&path)?.is_symlink());
    assert!(fs::read_to_string(&dotfile)?.contains("dark"));
    let aside = changed.set_aside.ok_or("not set aside")?;
    assert_eq!(aside.parent(), path.parent());
    Ok(())
}

#[test]
fn changes_at_the_same_moment_do_not_lose_each_other() -> Outcome {
    let place = Place::new()?;
    let ready = Barrier::new(4);
    for _ in 0..10 {
        fs::write(place.path(Level::User), "# mine\n")?;
        thread::scope(|scope| {
            scope.spawn(|| {
                ready.wait();
                place.files.set(Level::User, &THEME, &Theme::Dark).unwrap();
            });
            scope.spawn(|| {
                ready.wait();
                let size = TextSize::LARGEST;
                place.files.set(Level::User, &TEXT_SIZE, &size).unwrap();
            });
            scope.spawn(|| {
                ready.wait();
                let check = &CHECK_FOR_UPDATES;
                place.files.set(Level::User, check, &false).unwrap();
            });
            ready.wait();
        });
        let settings = place.files.read();
        assert_eq!(settings.get(&THEME), Theme::Dark);
        assert_eq!(settings.get(&TEXT_SIZE), TextSize::LARGEST);
        assert!(!settings.get(&CHECK_FOR_UPDATES));
        assert!(place.text(Level::User)?.starts_with("# mine\n"));
    }
    Ok(())
}

#[test]
fn a_project_level_needs_a_project() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = SettingsFiles::new(&Folders::inside(around.path(), Build::Release));
    let refused = files.set(Level::LocalProject, &THEME, &Theme::Dark);
    assert!(matches!(refused, Err(SetError::NoProject)));
    files.reset(Level::User, &THEME)?;
    assert!(!around.path().join("settings").exists());
    assert_eq!(files.read().get(&THEME), Theme::System);
    Ok(())
}

#[test]
fn a_name_in_the_way_is_not_thrown_away() -> Outcome {
    let place = Place::new()?;
    place.write(Level::User, "interface = \"mine\"\n")?;
    let refused = place.files.set(Level::User, &THEME, &Theme::Dark);
    let not_a_table = matches!(
        refused,
        Err(SetError::Change(ChangeError::NotATable { .. }))
    );
    assert!(not_a_table);
    assert_eq!(place.text(Level::User)?, "interface = \"mine\"\n");
    Ok(())
}

fn beside(path: &Path) -> usize {
    path.parent()
        .and_then(|folder| fs::read_dir(folder).ok())
        .map_or(0, Iterator::count)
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
        let place = Place::new().expect("a temporary folder");
        let text = format!("{}\n{tail}", lines.join("\n"));
        place.write(Level::User, &text).expect("a file");
        let settings = place.files.read();
        prop_assert!((75..=200).contains(&settings.get(&TEXT_SIZE).percent()));
        let path = place.path(Level::User);
        if let Ok(changed) = place.files.set(Level::User, &THEME, &Theme::Dark) {
                prop_assert_eq!(place.files.read().get(&THEME), Theme::Dark);
                if let Some(aside) = changed.set_aside {
                    prop_assert_eq!(fs::read_to_string(aside).expect("a copy"), text);
                }
            } else {
                prop_assert_eq!(place.text(Level::User).expect("the file"), text);
                prop_assert_eq!(beside(&path), 1);
            }
    }

    /// What is written is what is read.
    #[test]
    fn a_text_size_survives_the_file(percent in 75_u16..=200) {
        let place = Place::new().expect("a temporary folder");
        let size = TextSize::from_percent(percent).expect("inside the limits");
        place.files.set(Level::User, &TEXT_SIZE, &size).expect("saved");
        prop_assert_eq!(place.files.read().get(&TEXT_SIZE), size);
    }
}
