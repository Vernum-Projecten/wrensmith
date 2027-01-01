// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looking at a folder without running anything of it (PRJ-2).

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use proptest::prelude::{ProptestConfig, proptest};
use wrensmith_project::look::{
    BevySource, BevyVersion, Extent, FileProblemKind, Found, Game, Look, NoGame, RunsCode, Support,
    look_at, look_while,
};
use wrensmith_project::{PathError, bevy};

use crate::{Outcome, link, write};

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

fn package(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n{rest}\n")
}

fn lock(packages: &[(&str, &str, Option<&str>)]) -> String {
    let packages = packages.iter().map(|(name, version, source)| {
        let source = source.map_or_default(|source| {
            format!(
                "source = \"{source}\"
"
            )
        });
        format!(
            "[[package]]
name = \"{name}\"
version = \"{version}\"
{source}"
        )
    });
    let packages: Vec<String> = packages.collect();
    format!(
        "version = 4
{}",
        packages.join(
            "
"
        )
    )
}

struct Project(tempfile::TempDir);

impl Project {
    fn new(files: &[(&str, &str)]) -> std::io::Result<Self> {
        let project = Self(tempfile::tempdir()?);
        for (path, text) in files {
            write(&project.0.path().join("game").join(path), text)?;
        }
        Ok(project)
    }

    fn folder(&self) -> PathBuf {
        self.0.path().join("game")
    }

    fn look(&self) -> Result<Look, PathError> {
        look_at(&self.folder())
    }
}

/// Looks at a game with this dependency table and lock file.
fn with_bevy(rest: &str, locked: Option<&str>) -> Result<Game, Box<dyn std::error::Error>> {
    let manifest = package("game", rest);
    let mut files = vec![("Cargo.toml", manifest.as_str()), ("src/main.rs", "")];
    files.extend(locked.map(|locked| ("Cargo.lock", locked)));
    match Project::new(&files)?.look()?.found {
        Found::Game(game) => Ok(*game),
        other => Err(format!("{other:?}").into()),
    }
}

#[test]
fn a_game_with_the_supported_bevy_is_found() -> Outcome {
    let locked = lock(&[("bevy", "0.20.1", Some(CRATES_IO)), ("game", "0.1.0", None)]);
    let game = with_bevy("[dependencies]\nbevy = \"0.20\"", Some(&locked))?;
    assert_eq!(game.name, "game");
    assert_eq!(game.title, "game");
    assert_eq!(game.programs, ["game"]);
    assert_eq!(game.default_program, Some("game".into()));
    assert_eq!(game.bevy.extent, Extent::Whole);
    assert_eq!(game.bevy.version, BevyVersion::Exact(bevy::SUPPORTED));
    assert_eq!(game.bevy.source, BevySource::CratesIo);
    assert_eq!(game.bevy.support, Support::Supported);
    Ok(())
}

#[test]
fn without_a_lock_file_the_wish_in_the_manifest_counts() -> Outcome {
    for (wanted, support) in [
        ("0.20", Support::Supported),
        ("=0.20.0", Support::Supported),
        ("~0.20.1", Support::Supported),
        ("0.20.*", Support::Supported),
        (">=0.20, <0.21", Support::Supported),
        ("0.19.1", Support::TooOld),
        ("0.21", Support::TooNew),
        ("1.0", Support::TooNew),
        ("0.20.0-rc.1", Support::TestVersion),
        ("*", Support::Unknown),
        (">=0.18", Support::Unknown),
        ("0", Support::Unknown),
        ("no version", Support::Unknown),
    ] {
        let game = with_bevy(&format!("[dependencies]\nbevy = \"{wanted}\""), None)?;
        assert_eq!(game.bevy.support, support, "{wanted}");
        assert!(!matches!(game.bevy.version, BevyVersion::Exact(_)));
    }
    Ok(())
}

#[test]
fn the_lock_file_decides_which_version_is_built() -> Outcome {
    let two = lock(&[
        ("bevy", "0.19.1", Some(CRATES_IO)),
        ("bevy", "0.20.1", Some(CRATES_IO)),
    ]);
    for (wanted, version, support) in [
        ("0.19", "0.19.1", Support::TooOld),
        ("0.20", "0.20.1", Support::Supported),
        (">=0.19", "0.20.1", Support::Supported),
    ] {
        let game = with_bevy(&format!("[dependencies]\nbevy = \"{wanted}\""), Some(&two))?;
        assert_eq!(game.bevy.version, BevyVersion::Exact(version.parse()?));
        assert_eq!(game.bevy.support, support, "{wanted}");
    }
    // The lock file is older than the manifest, and Cargo will write it again.
    let game = with_bevy("[dependencies]\nbevy = \"0.21\"", Some(&two))?;
    assert_eq!(game.bevy.version, BevyVersion::Wanted("0.21".parse()?));
    assert_eq!(game.bevy.support, Support::TooNew);
    Ok(())
}

#[test]
fn bevy_with_another_name_or_from_another_place_is_recognised() -> Outcome {
    for (table, locked, source, support) in [
        (
            "[dependencies]\nengine = { package = \"bevy\", version = \"0.20\" }",
            None,
            BevySource::CratesIo,
            Support::Supported,
        ),
        (
            "[target.'cfg(unix)'.dependencies.bevy]\nversion = \"0.20\"",
            None,
            BevySource::CratesIo,
            Support::Supported,
        ),
        (
            "[dependencies]\nbevy = { git = \"https://github.com/bevyengine/bevy\" }",
            None,
            BevySource::Git,
            Support::Unknown,
        ),
        (
            "[dependencies]\nbevy = { git = \"https://github.com/bevyengine/bevy\" }",
            Some(lock(&[(
                "bevy",
                "0.21.0-dev",
                Some("git+https://github.com/bevyengine/bevy#1"),
            )])),
            BevySource::Git,
            Support::TooNew,
        ),
        (
            "[dependencies]\nbevy = { path = \"../bevy\" }",
            Some(lock(&[("bevy", "0.20.1", None)])),
            BevySource::Folder,
            Support::NotPublished,
        ),
        (
            "[dependencies]\nbevy = \"0.20\"\n[patch.crates-io]\nbevy = { git = \"https://a.b/c\" }",
            None,
            BevySource::Git,
            Support::NotPublished,
        ),
        (
            "[dependencies]\nbevy = { version = \"0.20\", registry = \"mine\" }",
            None,
            BevySource::OtherRegistry,
            Support::NotPublished,
        ),
    ] {
        let game = with_bevy(table, locked.as_deref())?;
        assert_eq!(game.bevy.source, source, "{table}");
        assert_eq!(game.bevy.support, support, "{table}");
    }
    Ok(())
}

#[test]
fn a_game_with_some_crates_of_bevy_is_told_apart() -> Outcome {
    let game = with_bevy(
        "[dependencies]\nbevy_ecs = \"0.20\"\nbevy_app = \"0.20\"\nbevy_egui = \"0.50\"",
        None,
    )?;
    let parts = vec!["bevy_app".to_owned(), "bevy_ecs".to_owned()];
    assert_eq!(game.bevy.extent, Extent::Parts(parts));
    assert_eq!(game.bevy.support, Support::PartsOnly);
    // Crates of other people have such names too.
    let other = package("game", "[dependencies]\nbevy_egui = \"0.50\"");
    let project = Project::new(&[("Cargo.toml", &other), ("src/main.rs", "")])?;
    assert_eq!(project.look()?.found, Found::NoGame(NoGame::WithoutBevy));
    Ok(())
}

const WORKSPACE: &str = r#"
[workspace]
members = ["crates/*", "tools/one"]
exclude = ["crates/old"]

[workspace.dependencies]
bevy = "0.20"
rules = { path = "crates/rules" }
"#;

#[test]
fn the_game_in_a_workspace_is_found_through_its_other_packages() -> Outcome {
    let inherits = package("island", "[dependencies]\nrules.workspace = true");
    let rules = package(
        "rules",
        "[dependencies]\nbevy = { workspace = true, features = [\"dev\"] }",
    );
    let old = package("old", "[dependencies]\nbevy = \"0.12\"");
    let project = Project::new(&[
        ("Cargo.toml", WORKSPACE),
        ("crates/island/Cargo.toml", &inherits),
        ("crates/island/src/main.rs", ""),
        ("crates/rules/Cargo.toml", &rules),
        ("crates/rules/src/lib.rs", ""),
        ("crates/old/Cargo.toml", &old),
        ("crates/old/src/main.rs", ""),
        ("crates/notes/readme.txt", ""),
    ])?;
    let look = project.look()?;
    let Found::Game(game) = &look.found else {
        return Err(format!("{:?}", look.found).into());
    };
    assert_eq!(game.name, "island");
    assert_eq!(game.bevy.support, Support::Supported);
    // Only the member that is named in full has to be there.
    let missing: Vec<_> = look.problems.iter().map(|one| one.file.clone()).collect();
    assert_eq!(missing, [Path::new("tools/one/Cargo.toml")]);
    Ok(())
}

#[test]
fn more_than_one_game_is_a_question_unless_the_workspace_answers_it() -> Outcome {
    let one = package("one", "[dependencies]\nbevy = \"0.20\"");
    let two = package("two", "[dependencies]\nbevy = \"0.20\"");
    let mut files = vec![
        ("Cargo.toml", "[workspace]\nmembers = [\"o*\", \"two\"]"),
        ("one/Cargo.toml", one.as_str()),
        ("one/src/main.rs", ""),
        ("two/Cargo.toml", two.as_str()),
        ("two/src/bin/play.rs", ""),
        ("two/src/bin/edit/main.rs", ""),
    ];
    let look = Project::new(&files)?.look()?;
    let Found::Several(games) = look.found else {
        return Err(format!("{:?}", look.found).into());
    };
    let names: Vec<_> = games.iter().map(|game| game.name.raw().as_str()).collect();
    assert_eq!(names, ["one", "two"]);
    let two = games.last().ok_or("no game")?;
    assert_eq!(two.programs, ["edit", "play"]);
    assert_eq!(two.default_program, None);
    if let Some(first) = files.first_mut() {
        first.1 = "[workspace]\nmembers = [\"one\", \"two\"]\ndefault-members = [\"two\"]";
    }
    let look = Project::new(&files)?.look()?;
    assert!(matches!(look.found, Found::Game(game) if game.name == "two"));
    Ok(())
}

#[test]
fn what_is_no_game_says_why() -> Outcome {
    let library = package("plugin", "[dependencies]\nbevy = \"0.20\"");
    for (files, found) in [
        (vec![("notes.txt", "")], Found::NoCargoProject),
        (
            vec![("Cargo.toml", library.as_str()), ("src/lib.rs", "")],
            Found::NoGame(NoGame::WithoutProgram),
        ),
        (
            vec![("Cargo.toml", "[workspace]\nmembers = []")],
            Found::NoGame(NoGame::WithoutBevy),
        ),
    ] {
        assert_eq!(Project::new(&files)?.look()?.found, found);
    }
    let around = tempfile::tempdir()?;
    assert!(matches!(
        look_at(&around.path().join("gone")),
        Err(PathError::Root { .. })
    ));
    Ok(())
}

#[test]
fn a_member_leads_to_the_workspace_that_it_belongs_to() -> Outcome {
    let member = package("one", "[dependencies]\nbevy.workspace = true");
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"one\"]\nexclude = [\"two\"]",
        ),
        ("one/Cargo.toml", &member),
        ("one/src/main.rs", ""),
        ("two/Cargo.toml", &package("two", "")),
        ("three/Cargo.toml", &package("three", "workspace = \"../\"")),
    ])?;
    let workspace = wrensmith_project::readable(&project.folder().canonicalize()?).into_owned();
    for folder in ["one", "three"] {
        assert_eq!(
            look_at(&project.folder().join(folder))?.found,
            Found::PartOf {
                workspace: workspace.clone().into()
            }
        );
    }
    let two = look_at(&project.folder().join("two"))?.found;
    assert_eq!(two, Found::NoGame(NoGame::WithoutBevy));
    Ok(())
}

#[test]
fn a_broken_or_strange_manifest_is_explained() -> Outcome {
    let large = format!("# {}", "a".repeat(1024 * 1024));
    let broken = Project::new(&[("Cargo.toml", "[package]\nname = ")])?.look()?;
    assert!(matches!(
        broken.found,
        Found::Broken(FileProblemKind::Syntax { line: 2, .. })
    ));
    let look = Project::new(&[("Cargo.toml", &large)])?.look()?;
    assert_eq!(look.found, Found::Broken(FileProblemKind::TooLarge));
    let project = Project::new(&[("Cargo.toml/inside", "")])?;
    assert_eq!(
        project.look()?.found,
        Found::Broken(FileProblemKind::NotAFile)
    );
    let project = Project::new(&[("notes.txt", "")])?;
    fs::write(project.folder().join("Cargo.toml"), [0xff, 0xfe, 0x00])?;
    assert_eq!(
        project.look()?.found,
        Found::Broken(FileProblemKind::NotText)
    );
    // Deep nesting must not end the app.
    let deep = format!("a = {}", "[".repeat(100_000));
    let look = Project::new(&[("Cargo.toml", &deep)])?.look()?;
    assert!(matches!(
        look.found,
        Found::Broken(FileProblemKind::Syntax { .. })
    ));
    // The rest of the project is still understood when only the lock file is broken.
    let game = package("game", "[dependencies]\nbevy = \"0.20\"");
    let look = Project::new(&[
        ("Cargo.toml", &game),
        ("src/main.rs", ""),
        ("Cargo.lock", "<<<<<<< ours"),
    ])?
    .look()?;
    assert!(matches!(look.found, Found::Game(_)));
    assert_eq!(look.problems.len(), 1);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_pipe_in_place_of_the_manifest_does_not_hold_us_up() -> Outcome {
    let project = Project::new(&[("notes.txt", "")])?;
    let socket = std::os::unix::net::UnixListener::bind(project.folder().join("Cargo.toml"))?;
    assert_eq!(
        project.look()?.found,
        Found::Broken(FileProblemKind::NotAFile)
    );
    drop(socket);
    Ok(())
}

/// Threat T-10: nothing outside the folder is read, also not through a link.
#[test]
fn a_link_that_leaves_the_folder_is_not_followed() -> Outcome {
    let secret = package("secret", "[dependencies]\nbevy = \"0.20\"");
    let project = Project::new(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"*\"]"),
        ("../elsewhere/Cargo.toml", &secret),
        ("../elsewhere/src/main.rs", ""),
    ])?;
    link(
        &project.0.path().join("elsewhere"),
        &project.folder().join("linked"),
    )?;
    let look = project.look()?;
    assert_eq!(look.found, Found::NoGame(NoGame::WithoutBevy));
    let problem = look.problems.first().ok_or("no problem")?;
    assert_eq!(problem.kind, FileProblemKind::Outside);
    fs::remove_file(project.folder().join("Cargo.toml"))?;
    link(
        &project.0.path().join("elsewhere/Cargo.toml"),
        &project.folder().join("Cargo.toml"),
    )?;
    let found = project.look()?.found;
    assert_eq!(found, Found::Broken(FileProblemKind::Outside));
    Ok(())
}

#[test]
fn links_in_a_circle_come_to_an_end() -> Outcome {
    let project = Project::new(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"**\"]"),
        (
            "a/Cargo.toml",
            &package("game", "[dependencies]\nbevy = \"0.20\""),
        ),
        ("a/src/main.rs", ""),
    ])?;
    link(&project.folder(), &project.folder().join("a/up"))?;
    let look = project.look()?;
    // The game is there once, and the list is whole.
    assert!(matches!(look.found, Found::Game(_)), "{:?}", look.found);
    assert!(!look.incomplete);
    Ok(())
}

#[test]
fn the_code_that_runs_during_a_build_is_listed() -> Outcome {
    let root = package(
        "game",
        "[dependencies]\nmaker = { path = \"maker\" }\nfar = { path = \"../far\" }\n\
         [build-dependencies]\nhelper = { path = \"helper\" }\n\
         [patch.crates-io]\nglam = { path = \"vendor/glam\" }",
    );
    let project = Project::new(&[
        ("Cargo.toml", &root),
        ("build.rs", ""),
        ("src/main.rs", ""),
        (
            "maker/Cargo.toml",
            &package("maker", "build = false\n[lib]\nproc-macro = true"),
        ),
        ("maker/build.rs", ""),
        (
            "helper/Cargo.toml",
            &package("helper", "build = \"make/it.rs\""),
        ),
        ("vendor/glam/Cargo.toml", &package("glam", "")),
        ("vendor/glam/build.rs", ""),
        ("unused/Cargo.toml", &package("unused", "")),
        ("unused/build.rs", ""),
    ])?;
    let code = project.look()?.code;
    assert_eq!(
        code.build_scripts,
        ["build.rs", "helper/make/it.rs", "vendor/glam/build.rs"].map(PathBuf::from)
    );
    assert_eq!(code.macros, [Path::new("maker")]);
    assert_eq!(code.outside, [Path::new("../far")]);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// Whatever somebody writes in the files, looking at them ends with an answer.
    #[test]
    fn any_text_gives_an_answer(manifest in "(\\[[a-z.-]{1,12}\\]\n|[a-z]{1,9} = [\\[{\"a-z0-9}\\]]{0,9}\n){0,9}", lock in ".{0,99}") {
        let files = [("Cargo.toml", manifest.as_str()), ("Cargo.lock", lock.as_str())];
        let project = Project::new(&files)?;
        project.look()?;
    }
}

/// Whether `cargo build` runs something is only a "no" when everything was read.
#[test]
fn code_that_we_cannot_see_is_never_called_none() -> Outcome {
    let of = |rest: &str| package("game", rest);
    let evil = package("evil", "");
    let large = format!("{}{evil}", "# padding\n".repeat(120_000));
    let uses = of("[dependencies]\nhelper = { path = \"helper\" }\n[workspace]");

    let member = of("[workspace]\nmembers = [\"../evil\"]");
    let project = Project::new(&[("Cargo.toml", &member), ("../evil/Cargo.toml", &evil)])?;
    let code = project.look()?.code;
    assert_eq!(code.outside, [Path::new("../evil")]);
    assert_eq!(code.runs(), RunsCode::Unknown);

    let project = Project::new(&[("Cargo.toml", &uses), ("../evil/Cargo.toml", &evil)])?;
    link(
        &project.0.path().join("evil"),
        &project.folder().join("helper"),
    )?;
    let code = project.look()?.code;
    let kinds: Vec<_> = code.unread.iter().map(|one| &one.kind).collect();
    assert_eq!(kinds, [&FileProblemKind::Outside]);
    assert_eq!(code.runs(), RunsCode::Unknown);

    let project = Project::new(&[("Cargo.toml", &uses), ("helper/Cargo.toml", &large)])?;
    let code = project.look()?.code;
    let kinds: Vec<_> = code.unread.iter().map(|one| &one.kind).collect();
    assert_eq!(kinds, [&FileProblemKind::TooLarge]);
    assert_eq!(code.runs(), RunsCode::Unknown);

    let project = Project::new(&[("Cargo.toml", "broken = ")])?;
    assert_eq!(project.look()?.code.runs(), RunsCode::Unknown);

    let project = Project::new(&[("Cargo.toml", &uses), ("helper/Cargo.toml", &evil)])?;
    assert_eq!(project.look()?.code.runs(), RunsCode::No);
    write(&project.folder().join("helper/build.rs"), "")?;
    assert_eq!(project.look()?.code.runs(), RunsCode::Yes);
    Ok(())
}

#[test]
fn a_project_cannot_keep_us_busy() -> Outcome {
    let patterns: Vec<String> = (0..2_000)
        .map(|number| format!("\"**/x{number}*/**\""))
        .collect();
    let rest = format!("[workspace]\nmembers = [{}]", patterns.join(","));
    let project = Project::new(&[("Cargo.toml", &package("game", &rest))])?;
    for number in 0..300 {
        fs::create_dir_all(project.folder().join(format!("d/{number}")))?;
    }
    let begun = Instant::now();
    let look = project.look()?;
    // On its own that would be over a million folders.
    assert!(look.incomplete && look.code.incomplete);
    assert_eq!(look.code.runs(), RunsCode::Unknown);
    assert!(
        begun.elapsed() < Duration::from_secs(30),
        "{:?}",
        begun.elapsed()
    );

    // The time is a limit of its own.
    let none = look_while(&project.folder(), Duration::ZERO, &|| true)?;
    assert!(none.is_some_and(|look| look.incomplete));
    Ok(())
}

/// A game can use Bevy through another package, and nobody knows that while its file cannot be used.
#[test]
fn a_package_that_cannot_be_read_is_named_when_no_game_is_found() -> Outcome {
    let game = package("game", "[dependencies]\nrules = { path = \"../rules\" }");
    let rules = package("rules", "[dependencies]\nbevy = \"0.20\"");
    let project = Project::new(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"game\"]"),
        ("game/Cargo.toml", &game),
        ("game/src/main.rs", ""),
        ("rules/Cargo.toml", &rules),
        ("rules/src/lib.rs", ""),
    ])?;
    assert!(matches!(project.look()?.found, Found::Game(_)));
    let file = project.folder().join("rules/Cargo.toml");
    let closed = Closed::new(&file)?;
    let Found::Unread(problem) = project.look()?.found else {
        return Err("nobody said which file it is".into());
    };
    assert_eq!(problem.file.raw(), Path::new("rules/Cargo.toml"));
    let kind = if cfg!(windows) {
        std::io::ErrorKind::ResourceBusy
    } else {
        std::io::ErrorKind::PermissionDenied
    };
    assert_eq!(problem.kind, FileProblemKind::Unreadable(kind));
    drop(closed);
    assert!(matches!(project.look()?.found, Found::Game(_)));
    fs::write(&file, "[package\n")?;
    let found = project.look()?.found;
    assert!(
        matches!(&found, Found::Unread(problem) if matches!(problem.kind, FileProblemKind::Syntax { .. })),
        "{found:?}"
    );
    // Cargo reads nothing in an excluded folder.
    let workspace = "[workspace]\nmembers = [\"*\"]\nexclude = [\"rules\"]";
    write(&project.folder().join("Cargo.toml"), workspace)?;
    write(
        &project.folder().join("game/Cargo.toml"),
        &package("game", ""),
    )?;
    assert_eq!(project.look()?.found, Found::NoGame(NoGame::WithoutBevy));
    Ok(())
}

/// A file that nobody can read for as long as this is there.
struct Closed {
    #[cfg(unix)]
    file: PathBuf,
    #[cfg(windows)]
    _held: fs::File,
}

impl Closed {
    #[cfg(unix)]
    fn new(file: &Path) -> std::io::Result<Self> {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(file, fs::Permissions::from_mode(0o000))?;
        Ok(Self { file: file.into() })
    }

    /// As a virus scanner does it.
    #[cfg(windows)]
    fn new(file: &Path) -> std::io::Result<Self> {
        use std::os::windows::fs::OpenOptionsExt as _;
        let held = fs::File::options().read(true).share_mode(0).open(file)?;
        Ok(Self { _held: held })
    }
}

#[cfg(unix)]
impl Drop for Closed {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        // The test that reads it afterwards notices when this fails.
        drop(fs::set_permissions(
            &self.file,
            fs::Permissions::from_mode(0o644),
        ));
    }
}

/// A busy computer can end the look at any step. Then a good game is never one that does not use Bevy.
#[test]
fn a_look_that_is_cut_off_anywhere_says_that_it_was_late() -> Outcome {
    const TIME: Duration = Duration::from_millis(50);
    let around = tempfile::tempdir()?;
    let workspace = "[workspace]\nmembers = [\"parts/*\"]\n";
    write(&around.path().join("Cargo.toml"), workspace)?;
    for (name, rest) in [
        ("rules", "[dependencies]\nbevy = \"0.20\""),
        ("game", "[dependencies]\nrules = { path = \"../rules\" }"),
    ] {
        let part = around.path().join("parts").join(name);
        write(&part.join("Cargo.toml"), &package(name, rest))?;
        write(&part.join("src/lib.rs"), "")?;
    }
    write(&around.path().join("parts/game/src/main.rs"), "")?;
    write(&around.path().join("parts/broken/Cargo.toml"), "[package\n")?;
    let cut_off_at = |step: usize| {
        let steps = Cell::new(0);
        let goes_on = || {
            steps.set(steps.get() + 1);
            if steps.get() == step {
                std::thread::sleep(TIME * 2);
            }
            true
        };
        look_while(around.path(), TIME, &goes_on)?
            .ok_or("it was stopped")
            .map_err(Box::<dyn std::error::Error>::from)
    };
    let steps = Cell::new(0);
    let count = || {
        steps.set(steps.get() + 1);
        true
    };
    let whole = look_while(around.path(), Duration::MAX, &count)?.ok_or("it was stopped")?;
    assert!(matches!(whole.found, Found::Game(_)) && !whole.late && !whole.incomplete);
    let (mut without_bevy, mut unread) = (0, 0);
    for step in 1..=steps.get() {
        let look = cut_off_at(step)?;
        assert!(look.late && look.incomplete, "{step}: {:?}", look.found);
        without_bevy += usize::from(matches!(look.found, Found::NoGame(NoGame::WithoutBevy)));
        unread += usize::from(matches!(look.found, Found::Unread(_)));
    }
    assert!(without_bevy > 0, "no look ended before Bevy was found");
    assert!(
        unread > 0,
        "no look ended between the broken file and the game"
    );
    Ok(())
}

#[test]
fn a_look_can_be_stopped() -> Outcome {
    let project = Project::new(&[("Cargo.toml", "[workspace]\nmembers = [\"**\"]")])?;
    for number in 0..50 {
        fs::create_dir_all(project.folder().join(number.to_string()))?;
    }
    let asked = Cell::new(0);
    let goes_on = || {
        asked.set(asked.get() + 1);
        asked.get() < 10
    };
    let look = look_while(&project.folder(), Duration::MAX, &goes_on)?;
    assert!(look.is_none());
    // After the first "no" there is no more work.
    assert_eq!(asked.get(), 10);
    Ok(())
}

/// Windows finds one folder for many names. The code in it runs in a build, whatever the name.
#[test]
fn a_package_with_an_unusual_name_for_its_folder_is_never_harmless() -> Outcome {
    let mut wrong = Vec::new();
    for named in [
        "helper",
        "HELPER",
        "helper.",
        "helper ",
        "helper::$INDEX_ALLOCATION",
        "C:helper",
        r"x\..\helper",
        "ALONGN~1",
    ] {
        for used in ["[dependencies.helper]\npath =", "[workspace]\nmembers ="] {
            let folder = tempfile::tempdir()?;
            let game = folder.path();
            let value = if used.contains("members") {
                format!("['{named}']")
            } else {
                format!("'{named}'")
            };
            write(
                &game.join("Cargo.toml"),
                &format!("[package]\nname = \"game\"\n{used} {value}\n"),
            )?;
            for package in ["helper", "a long name"] {
                write(
                    &game.join(package).join("Cargo.toml"),
                    "[package]\nname = \"helper\"\n",
                )?;
                write(&game.join(package).join("build.rs"), "")?;
            }
            let is_there = game.join(named).join("build.rs").is_file();
            let runs = look_at(game)?.code.runs();
            if is_there && runs == RunsCode::No {
                wrong.push(format!("{used} {value}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "code runs and we say that none does: {wrong:#?}"
    );
    Ok(())
}
