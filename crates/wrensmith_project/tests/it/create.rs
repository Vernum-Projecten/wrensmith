// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Making a project from a template, whole or not at all (PRJ-1).
//!
//! `wrensmith_build` builds and runs what comes out of it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use proptest::prelude::{ProptestConfig, prop_assert, proptest};
use wrensmith_project::create::{
    CreateError, Kind, NameError, NewProject, PlaceProblem, ProjectName, Template, templates,
};
use wrensmith_project::loader::{LoaderSource, Proposal, Wish, propose};
use wrensmith_project::look::{Found, Support, look_at};
use wrensmith_project::scenes::find;
use wrensmith_project::{bevy, colours};

use crate::{Outcome, link, write};

/// It has signs that mean something in Rust and in TOML, and a letter of another language.
const TITLE: &str = r#"Zoë's "big" {island} \ 島"#;

fn new<'a>(
    name: &str,
    parent: &'a Path,
    template: &'a Template,
) -> Result<NewProject<'a>, NameError> {
    Ok(NewProject {
        title: TITLE,
        name: ProjectName::new(name)?,
        parent,
        template,
        instructions_for_ai: true,
    })
}

/// Returns every name in a folder, also the hidden ones.
fn names(folder: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

#[test]
fn every_template_makes_a_project_that_the_app_can_open() -> Outcome {
    let templates = templates()?;
    let ids: Vec<_> = templates.iter().map(Template::id).collect();
    assert_eq!(ids, ["empty-3d", "empty-2d"]);
    let kinds: Vec<_> = templates.iter().map(Template::kind).collect();
    assert_eq!(kinds, [Kind::ThreeD, Kind::TwoD]);
    for template in &templates {
        let around = tempfile::tempdir()?;
        // The folder for all games does not exist on the first day.
        let games = around.path().join("my games");
        let created = new("my-island", &games, template)?.create()?;
        assert_eq!(names(&games)?, ["my-island"]);
        assert_eq!(
            names(created.root().folder())?,
            [
                ".gitignore",
                "AGENTS.md",
                "Cargo.toml",
                "assets",
                "src",
                "wrensmith.toml"
            ]
        );
        for file in [
            "Cargo.toml",
            "AGENTS.md",
            "src/lib.rs",
            "src/main.rs",
            "wrensmith.toml",
            "assets/scenes/first.bsn",
        ] {
            let text = fs::read_to_string(created.root().folder().join(file))?;
            assert!(
                !text.contains("{{") && !text.contains("SPDX"),
                "{file}: {text}"
            );
        }
        let code = |file| fs::read_to_string(created.root().folder().join("src").join(file));
        assert_eq!(code("main.rs")?, "fn main() {\n    my_island::main();\n}\n");
        let library = code("lib.rs")?;
        assert!(library.contains("#[bevy_main]\npub fn main() {"));
        let title = r#"title: "Zoë's \"big\" {island} \\ 島".into(),"#;
        assert!(library.contains(title), "{library}");
        let look = look_at(created.root().folder())?;
        assert_eq!(look.problems, []);
        assert_eq!(look.code.build_scripts, Vec::<PathBuf>::new());
        let Found::Game(game) = look.found else {
            return Err(format!("{:?}", look.found).into());
        };
        assert_eq!(game.name, "my-island");
        assert_eq!(game.title.raw(), TITLE);
        assert_eq!(game.bevy.support, Support::Supported);
        // The app has nothing to add to its own templates.
        assert_eq!(Wish::of(&game), Some(Wish::Add));
        let source = LoaderSource::of_this_version();
        let proposal = propose(created.root(), &game, Wish::Add, &source)?;
        assert_eq!(proposal, Proposal::default());
        // It can take its two lines away again, and `main.rs` has none of them.
        let proposal = propose(created.root(), &game, Wish::Remove, &source)?;
        let files: Vec<_> = proposal.changes.iter().map(|change| &change.file).collect();
        assert_eq!(files, [Path::new("src/lib.rs"), Path::new("Cargo.toml")]);
        assert_eq!(proposal.by_hand, []);
        let scenes = find(created.root());
        assert_eq!(scenes.scenes, [PathBuf::from("assets/scenes/first.bsn")]);
    }
    Ok(())
}

/// Then the inspector shows a colour for what a person clicks first.
#[test]
fn what_stands_in_the_first_scene_has_the_file_of_a_colour() -> Outcome {
    let around = tempfile::tempdir()?;
    let templates = templates()?;
    let template = templates.first().ok_or("none")?;
    let created = new("island", around.path(), template)?.create()?;
    let (root, assets) = (created.root(), Path::new("assets"));
    let files = names(&root.folder().join("assets/materials"))?;
    assert_eq!(files.len(), 2, "{files:?}");
    let scene = fs::read_to_string(root.folder().join("assets/scenes/first.bsn"))?;
    for file in files {
        let file = format!("materials/{file}");
        let colour = colours::colour_of(&file).ok_or("no colour")?;
        assert_eq!(colours::look(root, assets, colour), colours::Found::Right);
        assert!(scene.contains(&format!("(\"{file}#Material0/std\")")));
    }
    Ok(())
}

#[test]
fn the_instructions_for_ai_are_a_choice() -> Outcome {
    let around = tempfile::tempdir()?;
    let templates = templates()?;
    let mut project = new("quiet", around.path(), templates.first().ok_or("none")?)?;
    project.instructions_for_ai = false;
    let created = project.create()?;
    assert!(!names(created.root().folder())?.contains(&"AGENTS.md".to_owned()));
    Ok(())
}

#[test]
fn an_empty_folder_is_used_and_a_full_one_is_left_alone() -> Outcome {
    let around = tempfile::tempdir()?;
    let templates = templates()?;
    let template = templates.first().ok_or("none")?;
    fs::create_dir_all(around.path().join("empty"))?;
    new("empty", around.path(), template)?.create()?;
    write(&around.path().join("full/notes.txt"), "mine")?;
    write(&around.path().join("a-file"), "mine")?;
    link(&around.path().join("full"), &around.path().join("a-link"))?;
    for name in ["full", "a-file", "a-link", "empty"] {
        let refused = new(name, around.path(), template)?.create();
        assert!(
            matches!(refused, Err(CreateError::Place(PlaceProblem::Taken(_)))),
            "{name}: {refused:?}"
        );
    }
    assert_eq!(names(&around.path().join("full"))?, ["notes.txt"]);
    assert_eq!(names(around.path())?, ["a-file", "a-link", "empty", "full"]);
    Ok(())
}

#[test]
fn a_place_that_cannot_hold_a_project_is_explained() -> Outcome {
    let around = tempfile::tempdir()?;
    let templates = templates()?;
    let template = templates.first().ok_or("none")?;
    let project = new("game", Path::new("games"), template)?;
    assert!(matches!(project.check(), Err(PlaceProblem::NotAbsolute(_))));
    let file = around.path().join("file");
    fs::write(&file, "mine")?;
    let below = file.join("deeper");
    for parent in [&file, &below] {
        let refused = new("game", parent, template)?.create();
        assert!(
            matches!(&refused, Err(CreateError::Place(PlaceProblem::NotAFolder(path))) if *path == file),
            "{refused:?}"
        );
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn without_rights_nothing_is_left() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let around = tempfile::tempdir()?;
    let closed = around.path().join("closed");
    fs::create_dir_all(&closed)?;
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o555))?;
    let may_write_anywhere = fs::write(closed.join("probe"), "").is_ok();
    let templates = templates()?;
    let template = templates.first().ok_or("none")?;
    for parent in [closed.clone(), closed.join("games")] {
        let refused = new("game", &parent, template)?.create();
        if !may_write_anywhere {
            assert!(
                matches!(
                    refused,
                    Err(CreateError::Place(PlaceProblem::NoRights { .. }))
                ),
                "{refused:?}"
            );
        }
    }
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755))?;
    if !may_write_anywhere {
        assert_eq!(names(&closed)?, [""; 0]);
    }
    Ok(())
}

/// The system makes the first folder above the project, and then refuses the second.
#[test]
fn folders_above_a_failed_project_go_again() -> Outcome {
    let around = tempfile::tempdir()?;
    let parent = around.path().join("made").join("x".repeat(300));
    let templates = templates()?;
    let refused = new("game", &parent, &templates[0])?.create();
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(names(around.path())?, [""; 0]);
    Ok(())
}

/// The permissions are those that the user gives to every new folder.
#[cfg(unix)]
#[test]
fn a_project_has_ordinary_permissions() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let around = tempfile::tempdir()?;
    fs::create_dir_all(around.path().join("ordinary"))?;
    let templates = templates()?;
    let created = new("game", around.path(), templates.first().ok_or("none")?)?.create()?;
    let mode = |path: &Path| path.metadata().map(|found| found.permissions().mode());
    assert_eq!(
        mode(created.root().folder())?,
        mode(&around.path().join("ordinary"))?
    );
    Ok(())
}

/// What the app writes into a folder that is not whole yet, and how it knows one again.
const MARK: &str =
    "Wrensmith makes a new project in this folder. While the name of the folder starts with
.wrensmith-new- the project is not whole, and Wrensmith removes the folder after an hour.
In a folder with another name you can delete this file.
";

#[test]
fn what_a_crash_left_is_removed_and_nothing_else() -> Outcome {
    let around = tempfile::tempdir()?;
    let old = SystemTime::now() - Duration::from_hours(3);
    for name in [
        ".wrensmith-new-old",
        ".wrensmith-new-empty-old",
        ".wrensmith-new-notes-old",
        ".wrensmith-new-fresh",
        "old",
    ] {
        let folder = around.path().join(name);
        fs::create_dir_all(&folder)?;
        let is_empty = name.ends_with("empty-old");
        if !is_empty {
            write(&folder.join("src/main.rs"), "")?;
        }
        // The same name without the mark is a folder of somebody else.
        if !is_empty && !name.ends_with("notes-old") {
            write(&folder.join(".wrensmith-unfinished"), MARK)?;
        }
        #[cfg(unix)]
        if name.ends_with("old") {
            fs::File::open(&folder)?.set_modified(old)?;
        }
        #[cfg(windows)]
        if name.ends_with("old") {
            use std::os::windows::fs::OpenOptionsExt as _;
            // A folder only opens with this flag, FILE_FLAG_BACKUP_SEMANTICS.
            let mut options = fs::OpenOptions::new();
            let folder = options
                .write(true)
                .custom_flags(0x0200_0000)
                .open(&folder)?;
            folder.set_modified(old)?;
        }
    }
    let templates = templates()?;
    new("game", around.path(), templates.first().ok_or("none")?)?.create()?;
    assert_eq!(
        names(around.path())?,
        [
            ".wrensmith-new-fresh",
            ".wrensmith-new-notes-old",
            "game",
            "old"
        ]
    );
    Ok(())
}

#[test]
fn names_follow_the_rules_of_cargo_and_windows() {
    for (name, error) in [
        ("", NameError::Empty),
        ("my island", NameError::Sign(' ')),
        ("../out", NameError::Sign('.')),
        ("a/b", NameError::Sign('/')),
        ("é", NameError::Sign('é')),
        ("{{bevy}}", NameError::Sign('{')),
        ("2048", NameError::Start),
        ("-game", NameError::Start),
        ("_", NameError::Start),
        ("match", NameError::WordOfRust),
        ("Self", NameError::WordOfRust),
        ("gen", NameError::WordOfRust),
        ("test", NameError::Taken),
        ("deps", NameError::Taken),
        ("bevy", NameError::Taken),
        ("Std", NameError::Taken),
        ("wrensmith-loader", NameError::Taken),
        ("Wrensmith_Loader", NameError::Taken),
        // The code writes these without the sign at the end.
        ("match-", NameError::WordOfRust),
        ("core_", NameError::Taken),
        ("con", NameError::KeptByWindows),
        ("COM1", NameError::KeptByWindows),
    ] {
        assert_eq!(ProjectName::new(name), Err(error), "{name}");
    }
    assert_eq!(ProjectName::new(&"a".repeat(65)), Err(NameError::TooLong));
    for name in ["a", "my-island", "my_island", "Game2", "com10", "console"] {
        assert!(ProjectName::new(name).is_ok(), "{name}");
    }
}

#[test]
fn what_somebody_types_becomes_a_name() {
    for (text, name) in [
        ("My Island", Some("my-island")),
        ("my_game", Some("my_game")),
        ("2048", Some("game-2048")),
        ("  3D: the game! ", Some("game-3d-the-game")),
        ("Zoë’s farm", Some("zoes-farm")),
        ("Straße nach Łódź", Some("strasse-nach-lodz")),
        ("Моя игра", Some("moia-igra")),
        ("島", Some("dao")),
        ("../../out", Some("out")),
        ("match", Some("match-game")),
        ("CON", Some("con-game")),
        ("com¹", Some("com1-game")),
        ("nul.", Some("nul-game")),
        ("?!", None),
        ("", None),
    ] {
        let made = ProjectName::suggested(text);
        assert_eq!(made.as_ref().map(ProjectName::as_str), name, "{text}");
    }
}

/// Rust warns about a library with a capital letter or two `_` in a row, at every build.
#[test]
fn the_code_writes_the_name_as_rust_wants_it() -> Outcome {
    let around = tempfile::tempdir()?;
    let templates = templates()?;
    let template = templates.first().ok_or("none")?;
    for (name, in_code) in [("MyIsland", "myisland"), ("My--Island_2_", "my_island_2")] {
        let created = new(name, around.path(), template)?.create()?;
        let read = |file| fs::read_to_string(created.root().folder().join(file));
        let manifest = read("Cargo.toml")?;
        assert!(manifest.contains(&format!("name = \"{name}\"\n")));
        assert!(manifest.contains(&format!("[lib]\nname = \"{in_code}\"\n")));
        assert!(read("src/main.rs")?.contains(&format!("    {in_code}::main();\n")));
    }
    Ok(())
}

/// Cargo itself accepts every name that we accept.
#[test]
#[expect(
    clippy::disallowed_types,
    reason = "a test asks the real Cargo for its opinion"
)]
fn cargo_accepts_our_names() -> Outcome {
    let around = tempfile::tempdir()?;
    for name in [
        "a",
        "my-island",
        "my_island",
        "Game2",
        "com10",
        "console",
        "gen-game",
    ] {
        ProjectName::new(name)?;
        let cargo = std::process::Command::new(env!("CARGO"))
            .args(["new", "--vcs", "none", "--quiet", name])
            .current_dir(around.path())
            .output()?;
        assert!(cargo.status.success(), "{name}");
    }
    Ok(())
}

/// The list of what Bevy has is for the same version as the templates.
#[test]
fn there_is_a_list_of_values_for_the_supported_bevy() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bevy");
    let list = data.join(format!("{}.json", bevy::SUPPORTED));
    assert!(list.is_file(), "{}", list.display());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_suggestion_is_always_a_good_name(text in ".{0,90}") {
        if let Some(name) = ProjectName::suggested(&text) {
            prop_assert!(ProjectName::new(name.as_str()).is_ok(), "{}", name);
        }
    }
}
