// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The levels of a project in real files, with settings that a project may have.

use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;

use super::super::{
    CHECK_FOR_UPDATES, CONTRAST, Contrast, Kind, LANGUAGE, Language, Level, Place, ProblemKind,
    ProjectFolder, Reach, SetError, Setting, Settings, SettingsFiles, TEXT_SIZE, THEME, TextSize,
    Theme, ValueProblem, value,
};
use super::SIZE;
use crate::{Build, ChangeError, Folders, ProjectRoot};

/// A second one, so that a value of a file can count while the other is wrong.
const LOOK: Setting<Theme> = Setting::new(
    "test.look",
    Reach::EveryLevel,
    || Theme::System,
    value::read_theme,
    |theme| theme.name().into(),
);

struct Setup {
    around: TempDir,
    files: SettingsFiles,
    project: ProjectRoot,
}

impl Setup {
    fn new() -> Self {
        let around = tempfile::tempdir().unwrap();
        fs::create_dir_all(around.path().join("app/settings/projects")).unwrap();
        fs::create_dir_all(around.path().join("game")).unwrap();
        let folders = Folders::inside(&around.path().join("app"), Build::Release);
        Self {
            project: ProjectRoot::open(around.path().join("game")).unwrap(),
            files: SettingsFiles::new(&folders),
            around,
        }
    }

    fn read(&self) -> Settings {
        self.files.read_known(Some(&self.project), &[&LOOK, &SIZE])
    }

    fn place(&self, level: Level) -> Place<'_> {
        match level {
            Level::Default | Level::User => Place::User,
            Level::SharedProject => Place::SharedProject(&self.project),
            Level::LocalProject => Place::LocalProject(&self.project),
        }
    }

    fn path(&self, level: Level) -> PathBuf {
        self.files.target(self.place(level)).unwrap().file
    }

    fn write(&self, level: Level, text: &str) {
        fs::write(self.path(level), text).unwrap();
    }

    fn text(&self, level: Level) -> String {
        fs::read_to_string(self.path(level)).unwrap()
    }
}

fn size(percent: u16) -> TextSize {
    TextSize::from_percent(percent).unwrap()
}

#[test]
fn each_level_wins_over_the_ones_before_it() {
    let setup = Setup::new();
    for (level, percent) in [
        (Level::User, 110),
        (Level::SharedProject, 120),
        (Level::LocalProject, 130),
    ] {
        setup
            .files
            .set(setup.place(level), &SIZE, &size(percent))
            .unwrap();
        let settings = setup.read();
        assert_eq!(settings.get(&SIZE), size(percent));
        assert_eq!(settings.level(&SIZE), level);
    }
    setup
        .files
        .reset(Place::LocalProject(&setup.project), &SIZE)
        .unwrap();
    setup
        .files
        .reset(Place::SharedProject(&setup.project), &SIZE)
        .unwrap();
    let settings = setup.read();
    assert_eq!(settings.level(&SIZE), Level::User);
}

#[test]
fn shared_settings_stand_in_their_table_beside_the_rest() {
    let setup = Setup::new();
    setup.write(
        Level::SharedProject,
        "# Our game\nversion = 1\nbevy = \"0.20\"\n\n[window]\ntitle = \"Game\"\n",
    );
    let level = Level::SharedProject;
    setup
        .files
        .set(setup.place(level), &LOOK, &Theme::Light)
        .unwrap();
    assert_eq!(
        setup.text(level),
        "# Our game\nversion = 1\nbevy = \"0.20\"\n\n[window]\ntitle = \"Game\"\n\n[settings.test]\nlook = \"light\"\n",
    );
    assert_eq!(setup.read().get(&LOOK), Theme::Light);
    // The same names outside the table are something else.
    setup.write(level, "test.look = \"dark\"\n");
    assert_eq!(setup.read().get(&LOOK), Theme::System);
}

#[test]
fn one_wrong_value_leaves_the_others_and_falls_back() {
    let setup = Setup::new();
    setup.write(Level::User, "[test]\nsize = 110\nlook = \"dark\"\n");
    setup.write(
        Level::LocalProject,
        "[test]\nsize = \"big\"\nlook = \"light\"\n",
    );
    let settings = setup.read();
    assert_eq!(settings.get(&SIZE), size(110));
    assert_eq!(settings.level(&SIZE), Level::User);
    assert_eq!(settings.get(&LOOK), Theme::Light);
    let [problem] = settings.problems() else {
        panic!("one problem: {:?}", settings.problems());
    };
    assert_eq!(problem.level, Level::LocalProject);
    assert_eq!(problem.file, setup.path(Level::LocalProject));
    let reported = matches!(
        problem.kind,
        ProblemKind::Value {
            setting: "test.size",
            reason: ValueProblem::WrongKind(Kind::WholeNumber),
            ..
        }
    );
    assert!(reported, "{problem:?}");
}

/// A downloaded project could bring such a file along, so it is not a place for settings.
#[test]
fn settings_in_the_local_folder_of_a_project_do_not_count() {
    let setup = Setup::new();
    let local = setup.around.path().join("game/.wrensmith");
    fs::create_dir_all(&local).unwrap();
    fs::write(local.join("settings.toml"), "test.look = \"dark\"\n").unwrap();
    let settings = setup.read();
    assert_eq!(settings.get(&LOOK), Theme::System);
    let place = Place::LocalProject(&setup.project);
    setup.files.set(place, &LOOK, &Theme::Light).unwrap();
    assert_eq!(setup.read().level(&LOOK), Level::LocalProject);
    // The folder can go without a loss, and nothing of ours came into the project.
    fs::remove_dir_all(&local).unwrap();
    assert_eq!(setup.read().get(&LOOK), Theme::Light);
    assert_eq!(fs::read_dir(setup.project.folder()).unwrap().count(), 0);
}

#[test]
fn settings_on_this_computer_say_which_project_they_belong_to() {
    let setup = Setup::new();
    let place = Place::LocalProject(&setup.project);
    setup.files.set(place, &LOOK, &Theme::Light).unwrap();
    let files = setup.files.projects().unwrap();
    let [file] = files.as_slice() else {
        panic!("{files:?}");
    };
    let name = file.file.file_name().unwrap().to_string_lossy();
    assert!(name.starts_with("game-"), "{name}");
    assert!(
        file.file
            .starts_with(setup.around.path().join("app/settings/projects"))
    );
    let project = file.project.as_ref().unwrap();
    assert_eq!(project.canonicalize().unwrap(), setup.project.folder());
    assert_eq!(file.folder, ProjectFolder::Present);
    let text = fs::read_to_string(&file.file).unwrap();
    let folder = toml_edit::Value::from(project.to_string_lossy().into_owned());
    assert_eq!(
        text,
        format!("version = 1\nproject = {folder}\n\n[test]\nlook = \"light\"\n")
    );
}

#[test]
fn a_project_that_moved_starts_again_and_its_old_file_is_found() {
    let setup = Setup::new();
    let place = Place::LocalProject(&setup.project);
    setup.files.set(place, &LOOK, &Theme::Light).unwrap();
    fs::write(
        setup
            .path(Level::LocalProject)
            .with_extension("broken-1.toml"),
        "",
    )
    .unwrap();
    let moved = setup.around.path().join("moved");
    fs::rename(setup.project.folder(), &moved).unwrap();
    let moved = ProjectRoot::open(moved).unwrap();
    assert_eq!(setup.files.read(Some(&moved)).get(&LOOK), Theme::System);
    let place = Place::LocalProject(&moved);
    setup.files.set(place, &LOOK, &Theme::Dark).unwrap();
    let folders: Vec<_> = setup
        .files
        .projects()
        .unwrap()
        .iter()
        .map(|file| file.folder)
        .collect();
    // The names start with `game-` and `moved-`.
    assert_eq!(folders, [ProjectFolder::Gone, ProjectFolder::Present]);
    let old = setup.files.projects().unwrap().remove(0);
    assert_eq!(
        old.project.as_deref().and_then(|path| path.file_name()),
        Some("game".as_ref())
    );
    fs::write(&old.file, "nothing to read [").unwrap();
    assert_eq!(
        setup.files.projects().unwrap().remove(0).folder,
        ProjectFolder::Unknown
    );
}

/// The look, the language and the updates belong to the person, and not to what they work on.
#[test]
fn a_project_changes_no_setting_of_the_person() {
    let shared = "[settings]\nupdates.check = false\n[settings.interface]\ntheme = \"dark\"\ncontrast = \"strong\"\ntext_size = 200\nlanguage = \"xx\"\n";
    let local = shared
        .replace("[settings]\n", "")
        .replace("[settings.interface]", "[interface]");
    for (level, text) in [
        (Level::SharedProject, shared),
        (Level::LocalProject, local.as_str()),
    ] {
        let setup = Setup::new();
        setup.write(Level::User, "interface.theme = \"light\"\n");
        setup.write(level, text);
        let settings = setup.files.read(Some(&setup.project));
        assert_eq!(settings.get(&THEME), Theme::Light);
        assert_eq!(settings.get(&CONTRAST), Contrast::System);
        assert_eq!(settings.get(&TEXT_SIZE), TextSize::NORMAL);
        assert_eq!(settings.get(&LANGUAGE), Language::System);
        assert!(settings.get(&CHECK_FOR_UPDATES));
        let problems = settings.problems().iter();
        let refused: Vec<_> = problems
            .filter_map(|problem| match problem.kind {
                ProblemKind::NotAllowed { setting } => Some((problem.level, setting)),
                _ => None,
            })
            .collect();
        let expected = [
            THEME.name(),
            CONTRAST.name(),
            TEXT_SIZE.name(),
            LANGUAGE.name(),
            CHECK_FOR_UPDATES.name(),
        ];
        assert_eq!(refused, expected.map(|name| (level, name)));

        let place = setup.place(level);
        let not_allowed = |outcome| matches!(outcome, Err(SetError::NotAllowed { .. }));
        assert!(not_allowed(setup.files.set(place, &THEME, &Theme::Dark)));
        let strong = Contrast::Strong;
        assert!(not_allowed(setup.files.set(place, &CONTRAST, &strong)));
        assert!(not_allowed(setup.files.set(place, &TEXT_SIZE, &size(90))));
        let check = &CHECK_FOR_UPDATES;
        assert!(not_allowed(setup.files.set(place, check, &false)));
        assert_eq!(setup.text(level), text);
        // Repairing the file is possible.
        setup.files.reset(place, &THEME).unwrap();
        assert_eq!(
            setup.files.read(Some(&setup.project)).problems().len(),
            expected.len() - 1
        );
    }
}

#[test]
fn a_file_of_a_newer_version_is_never_written() {
    let setup = Setup::new();
    for level in [Level::User, Level::SharedProject, Level::LocalProject] {
        let text =
            "version = 2\n[interface]\ntheme = \"dark\"\n[settings.interface]\ntheme = \"dark\"\n";
        setup.write(level, text);
        let settings = setup.files.read(Some(&setup.project));
        assert_eq!(settings.get(&THEME), Theme::System);
        let problem = settings.problems().last().unwrap();
        assert!(matches!(problem.kind, ProblemKind::Newer(2)));
        let refused = setup.files.reset(setup.place(level), &THEME);
        let newer = matches!(
            refused,
            Err(SetError::Change(ChangeError::Newer {
                found: 2,
                known: 1,
                ..
            }))
        );
        assert!(newer);
        assert_eq!(setup.text(level), text);
    }
    // Nothing was set aside either.
    let there = setup.around.path().join("app/settings").read_dir().unwrap();
    assert_eq!(there.count(), 2);
}
