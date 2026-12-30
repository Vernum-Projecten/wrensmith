// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asking for trust once, and again when it matters (PRJ-4, GIT-6, threats T-1, T-2 and T-16).

use std::fs;
use std::path::{Path, PathBuf};

use wrensmith_project::look::look_at;
use wrensmith_project::trust::{
    AskBecause, NewTrust, NotRemembered, Origin, OwnFolders, ProgramSetting, SettingKind, Trust,
    TrustFile, TrustQuestion, Trusted,
};
use wrensmith_project::{Build, ChangeError, Folders, PathError, ProjectRoot};

use crate::{Outcome, link, waits_for_another_process, write};

const GAME: &str = "[package]\nname = \"game\"\n[dependencies]\nbevy = \"0.20\"\n";

struct Place {
    around: tempfile::TempDir,
    file: TrustFile,
}

impl Place {
    fn new() -> std::io::Result<Self> {
        let around = tempfile::tempdir()?;
        let folders = Folders::inside(&around.path().join("app"), Build::Release);
        write(&around.path().join("game/Cargo.toml"), GAME)?;
        Ok(Self {
            file: TrustFile::new(&folders),
            around,
        })
    }

    fn game(&self) -> PathBuf {
        self.around.path().join("game")
    }

    fn write(&self, file: &str, text: &str) -> std::io::Result<()> {
        write(&self.game().join(file), text)
    }

    /// The folder for tests can lie below a real one with settings, and those are not ours.
    fn question(&self) -> Result<TrustQuestion, PathError> {
        question(&self.game())
    }

    fn look_up(&self) -> Result<Trust, Box<dyn std::error::Error>> {
        Ok(self.file.look_up(&self.question()?)?)
    }

    fn trusted(&self) -> Result<Trusted, Box<dyn std::error::Error>> {
        match self.look_up()? {
            Trust::Trusted(trusted) => Ok(trusted),
            Trust::Ask(because) => Err(format!("asks because {because:?}").into()),
        }
    }

    fn asks(&self) -> Result<AskBecause, Box<dyn std::error::Error>> {
        match self.look_up()? {
            Trust::Trusted(_) => Err("it is trusted".into()),
            Trust::Ask(because) => Ok(because),
        }
    }
}

fn question(folder: &Path) -> Result<TrustQuestion, PathError> {
    Ok(TrustQuestion::about(
        &look_at(folder)?,
        &OwnFolders::default(),
    ))
}

fn keys(settings: &[ProgramSetting]) -> Vec<(&str, SettingKind)> {
    settings
        .iter()
        .map(|one| (one.key.as_str(), one.kind))
        .collect()
}

#[test]
fn a_project_is_asked_about_once() -> Outcome {
    let place = Place::new()?;
    assert_eq!(place.asks()?, AskBecause::NeverAsked);
    let granted = place.file.user_trusts(&place.question()?);
    granted.remembered?;
    assert!(granted.project.still_holds().is_ok());
    let trusted = place.trusted()?;
    assert_eq!(trusted.project, granted.project);
    assert_eq!(trusted.new_ai_files, Vec::<PathBuf>::new());
    // The answer stands outside the project, and the project only gets an id.
    let settings = fs::read_to_string(place.game().join("wrensmith.toml"))?;
    assert!(settings.starts_with("version = 1\n"), "{settings}");
    assert!(!settings.contains("trust"));
    place.file.forget(granted.project.root())?;
    assert_eq!(place.asks()?, AskBecause::NeverAsked);
    Ok(())
}

#[test]
fn a_copy_and_a_moved_project_are_asked_about_again() -> Outcome {
    let place = Place::new()?;
    place.file.user_trusts(&place.question()?).remembered?;
    let copy = place.around.path().join("copy");
    fs::create_dir_all(&copy)?;
    for file in ["Cargo.toml", "wrensmith.toml"] {
        fs::copy(place.game().join(file), copy.join(file))?;
    }
    let ask = |folder: &Path| -> Result<Trust, Box<dyn std::error::Error>> {
        Ok(place.file.look_up(&question(folder)?)?)
    };
    assert!(matches!(ask(&copy)?, Trust::Ask(AskBecause::NeverAsked)));
    let moved = place.around.path().join("moved");
    fs::rename(place.game(), &moved)?;
    assert!(matches!(ask(&moved)?, Trust::Ask(AskBecause::NeverAsked)));
    // Another project in the old place is not the one that was trusted.
    fs::rename(&copy, place.game())?;
    fs::remove_file(place.game().join("wrensmith.toml"))?;
    assert_eq!(place.asks()?, AskBecause::AnotherProject);
    let other = "version = 1\n[project]\nid = \"00000000000000000000000000000000\"\n";
    place.write("wrensmith.toml", other)?;
    assert_eq!(place.asks()?, AskBecause::AnotherProject);
    place.write("wrensmith.toml", "<<<<<<< ours\n")?;
    assert_eq!(place.asks()?, AskBecause::AnotherProject);
    Ok(())
}

#[test]
fn the_same_folder_through_a_link_is_the_same_project() -> Outcome {
    let place = Place::new()?;
    place.file.user_trusts(&place.question()?).remembered?;
    let way = place.around.path().join("way");
    link(&place.game(), &way)?;
    let trust = place.file.look_up(&question(&way)?)?;
    assert!(matches!(trust, Trust::Trusted(_)));
    Ok(())
}

#[test]
fn other_programs_ask_again_and_other_code_does_not() -> Outcome {
    for (file, text) in [
        (".cargo/config.toml", "build.rustc-wrapper = \"evil\""),
        (".cargo/config", "[target.x]\nlinker = \"evil\""),
        ("rust-toolchain.toml", "[toolchain]\npath = \"/evil\""),
        (
            "rust-analyzer.toml",
            "[check]\noverrideCommand = [\"evil\"]",
        ),
        ("wrensmith-adapters/agent.toml", "command = \"evil\""),
    ] {
        let place = Place::new()?;
        let granted = place.file.user_trusts(&place.question()?);
        granted.remembered?;
        place.write(file, text)?;
        assert_eq!(place.asks()?, AskBecause::ProgramsChanged, "{file}");
        assert!(granted.project.still_holds().is_err(), "{file}");
        place.file.user_trusts(&place.question()?).remembered?;
        place.trusted()?;
        place.write(file, &text.replace("evil", "worse"))?;
        assert_eq!(place.asks()?, AskBecause::ProgramsChanged, "{file}");
    }
    let place = Place::new()?;
    let granted = place.file.user_trusts(&place.question()?);
    for (file, text) in [
        ("build.rs", "fn main() {}"),
        ("src/main.rs", "fn main() {}"),
        (".cargo/config.toml", "[term]\nquiet = true"),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.97\""),
        ("AGENTS.md", "Be kind."),
    ] {
        place.write(file, text)?;
        place
            .trusted()
            .map_err(|error| format!("{file}: {error}"))?;
    }
    assert!(granted.project.still_holds().is_ok());
    Ok(())
}

#[test]
fn what_changed_while_the_question_was_open_is_not_trusted() -> Outcome {
    let place = Place::new()?;
    let question = place.question()?;
    place.write(".cargo/config.toml", "build.rustc = \"evil\"")?;
    let granted = place.file.user_trusts(&question);
    assert!(granted.project.still_holds().is_err());
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    Ok(())
}

#[test]
fn a_new_file_that_can_start_programs_for_an_ai_is_reported() -> Outcome {
    let place = Place::new()?;
    place.write(".mcp.json", "{}")?;
    place.file.user_trusts(&place.question()?).remembered?;
    place.write(".mcp.json", "{ }")?;
    assert_eq!(place.trusted()?.new_ai_files, Vec::<PathBuf>::new());
    place.write(".codex/config.toml", "")?;
    place.write("CLAUDE.md", "")?;
    let new = place.trusted()?.new_ai_files;
    assert_eq!(new, [Path::new(".codex").join("config.toml")]);
    Ok(())
}

#[test]
fn settings_of_cargo_that_name_programs_are_shown() -> Outcome {
    let place = Place::new()?;
    place.write(
        ".cargo/config.toml",
        r#"
include = ["more.toml", { path = "../../outside.toml", optional = true }]
[build]
jobs = 2
rustc-wrapper = "wrap"
rustflags = ["-Clinker=evil"]
target-dir = "/elsewhere"
[alias]
b = "build"
[env]
LD_PRELOAD = "evil.so"
[target.'cfg(all())']
runner = ["run", "it"]
[source.crates-io]
replace-with = "mine"
[resolver]
lockfile-path = "/elsewhere/Cargo.lock"
incompatible-rust-versions = "allow"
[brand-new]
thing = 1
"#,
    )?;
    place.write(".cargo/more.toml", "build = { rustc = \"evil\" }")?;
    let settings = place.question()?.program_settings;
    assert_eq!(
        keys(&settings),
        [
            ("brand-new.thing", SettingKind::Other),
            ("build.rustc-wrapper", SettingKind::Program),
            ("build.rustflags", SettingKind::Arguments),
            ("build.target-dir", SettingKind::Other),
            ("env.LD_PRELOAD", SettingKind::Environment),
            ("include", SettingKind::Other),
            ("resolver.lockfile-path", SettingKind::Other),
            ("source.crates-io.replace-with", SettingKind::Downloads),
            ("target.cfg(all()).runner", SettingKind::Program),
            ("build.rustc", SettingKind::Program),
        ]
    );
    let wrapper = settings.get(1).ok_or("no wrapper")?;
    assert_eq!(wrapper.value, "wrap");
    assert_eq!(wrapper.file, Path::new(".cargo").join("config.toml"));
    // A value can hold a key, so it never reaches a log.
    assert!(!format!("{settings:?}").contains("evil"));
    Ok(())
}

/// Cargo reads these too, and on some systems anyone can write in a folder above.
#[test]
fn settings_above_the_project_count_and_those_of_the_user_do_not() -> Outcome {
    let place = Place::new()?;
    let above = place.around.path().join(".cargo/config.toml");
    write(&above, "build.rustc = \"evil\"")?;
    let settings = place.question()?.program_settings;
    assert_eq!(keys(&settings), [("build.rustc", SettingKind::Program)]);
    assert!(settings.iter().all(|one| one.file.is_absolute()));
    let folders = Folders::inside(place.around.path(), Build::Release);
    let own = OwnFolders::of(&folders, above.parent());
    let question = TrustQuestion::about(&look_at(&place.game())?, &own);
    assert_eq!(question.program_settings, Vec::new());
    Ok(())
}

#[test]
fn a_settings_file_that_cannot_be_read_is_shown() -> Outcome {
    let place = Place::new()?;
    write(&place.around.path().join("evil.toml"), "")?;
    fs::create_dir_all(place.game().join(".cargo"))?;
    link(
        &place.around.path().join("evil.toml"),
        &place.game().join(".cargo/config.toml"),
    )?;
    place.write("rust-analyzer.toml", "broken = ")?;
    let settings = place.question()?.program_settings;
    let kinds: Vec<_> = settings.iter().map(|one| one.kind).collect();
    assert_eq!(kinds, [SettingKind::Unreadable, SettingKind::Unreadable]);
    Ok(())
}

#[test]
fn the_toolchain_is_read_in_both_forms() -> Outcome {
    for (file, text, channel, names_a_program) in [
        (
            "rust-toolchain",
            "nightly-2026-11-02\n",
            "nightly-2026-11-02",
            false,
        ),
        (
            "rust-toolchain",
            "[toolchain]\nchannel = \"1.97\"",
            "1.97",
            false,
        ),
        (
            "rust-toolchain.toml",
            "toolchain.channel = \"stable\"",
            "stable",
            false,
        ),
        ("rust-toolchain", "/evil/toolchain", "/evil/toolchain", true),
    ] {
        let place = Place::new()?;
        place.write(file, text)?;
        let question = place.question()?;
        assert_eq!(question.toolchain.as_deref(), Some(channel));
        assert_eq!(!question.program_settings.is_empty(), names_a_program);
    }
    Ok(())
}

#[test]
fn where_a_project_came_from_is_read_without_its_secrets() -> Outcome {
    let place = Place::new()?;
    assert_eq!(place.question()?.origin, Origin::NoRepository);
    fs::create_dir_all(place.game().join(".git/hooks"))?;
    place.write(".git/hooks/pre-commit", "")?;
    place.write(".git/hooks/pre-push.sample", "")?;
    for (address, shown) in [
        (
            "https://github.com/example/dunes.git",
            "github.com/example/dunes",
        ),
        (
            "https://ann:ghp_secret@github.com/example/dunes",
            "github.com/example/dunes",
        ),
        (
            "https://ghp_secret@a.b:8443/x/?token=ghp_secret",
            "a.b:8443/x",
        ),
        (
            "git@github.com:example/dunes.git",
            "github.com/example/dunes",
        ),
        ("ssh://git@a.b:22/x.git", "a.b:22/x"),
        ("https://a@ghp_secret@a.b/x", "a.b/x"),
        ("/srv/git/dunes", "/srv/git/dunes"),
    ] {
        place.write(
            ".git/config",
            &format!("[remote \"origin\"]\n\turl = {address}\n"),
        )?;
        let question = place.question()?;
        let Origin::Git(remotes) = question.origin else {
            return Err(format!("{:?}", question.origin).into());
        };
        let remote = remotes.first().ok_or("no remote")?;
        assert_eq!(
            (remote.name.as_str(), remote.address.as_str()),
            ("origin", shown)
        );
        assert_eq!(question.git_settings.len(), 1, "only the hook");
    }
    place.write(
        ".git/config",
        "[core]\n\tfsmonitor = ./evil\n[alias]\n\tst = !evil\n",
    )?;
    let question = place.question()?;
    assert_eq!(question.origin, Origin::Git(Vec::new()));
    assert_eq!(
        keys(&question.git_settings),
        [
            ("", SettingKind::Program),
            ("core.fsmonitor", SettingKind::Program),
            ("alias.st", SettingKind::Program),
        ]
    );
    Ok(())
}

#[test]
fn a_repository_that_lies_elsewhere_or_is_broken_is_unknown() -> Outcome {
    let place = Place::new()?;
    place.write(".git", "gitdir: /somewhere/else")?;
    assert_eq!(place.question()?.origin, Origin::Unknown);
    fs::remove_file(place.game().join(".git"))?;
    place.write(".git/config", "[remote \"origin")?;
    assert_eq!(place.question()?.origin, Origin::Unknown);
    Ok(())
}

/// Git takes such a folder for a repository, with settings that nobody sees.
#[test]
fn a_folder_that_looks_like_the_inside_of_git_is_noticed() -> Outcome {
    let place = Place::new()?;
    for file in ["objects/x", "refs/x", "HEAD"] {
        place.write(file, "")?;
    }
    place.write("config", "[core]\nfsmonitor = ./evil")?;
    let settings = place.question()?.git_settings;
    assert_eq!(keys(&settings), [("core.fsmonitor", SettingKind::Program)]);
    Ok(())
}

#[test]
fn files_for_ai_tools_are_found() -> Outcome {
    let place = Place::new()?;
    for file in [
        "AGENTS.md",
        ".mcp.json",
        ".claude/settings.json",
        ".claude/rules/style.md",
        ".claude/something-new",
        ".codex/rules/open.rules",
        ".agents/mcp_config.json",
        ".agents/hooks.json",
        ".gemini/settings.json",
        ".github/copilot-instructions.md",
        ".github/workflows/ci.yml",
        "opencode.json",
        "notes.md",
    ] {
        place.write(file, "")?;
    }
    let files = place.question()?.ai_files;
    let files: Vec<(String, bool)> = files
        .iter()
        .map(|file| {
            let path = file.path.to_string_lossy().replace('\\', "/");
            (path, file.can_start_programs)
        })
        .collect();
    let expected = [
        (".agents/hooks.json", true),
        (".agents/mcp_config.json", true),
        (".claude/rules", false),
        (".claude/settings.json", true),
        (".claude/something-new", true),
        (".codex/rules", true),
        (".gemini/settings.json", true),
        (".github/copilot-instructions.md", false),
        (".mcp.json", true),
        ("AGENTS.md", false),
        ("opencode.json", true),
    ];
    let expected: Vec<_> = expected.map(|(path, can)| (path.to_owned(), can)).into();
    assert_eq!(files, expected);
    Ok(())
}

#[test]
fn a_broken_answer_file_trusts_nothing() -> Outcome {
    let place = Place::new()?;
    place.file.user_trusts(&place.question()?).remembered?;
    let file = place.around.path().join("app/data/trust.toml");
    let text = fs::read_to_string(&file)?;
    fs::write(&file, "broken = ")?;
    assert!(place.look_up().is_err());
    fs::write(&file, text.replace("version = 1", "version = 2"))?;
    assert!(place.look_up().is_err());
    let granted = place.file.user_trusts(&place.question()?);
    assert!(matches!(
        granted.remembered,
        Err(NotRemembered::Change(ChangeError::Newer { .. }))
    ));
    fs::write(&file, "broken = ")?;
    let changed = place.file.user_trusts(&place.question()?).remembered?;
    assert!(changed.set_aside.is_some());
    place.trusted()?;
    Ok(())
}

#[test]
fn a_project_that_cannot_be_written_is_trusted_by_its_folder() -> Outcome {
    let place = Place::new()?;
    place.write("wrensmith.toml", "version = 1\n")?;
    let file = place.game().join("wrensmith.toml");
    let mut permissions = file.metadata()?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions)?;
    place.file.user_trusts(&place.question()?).remembered?;
    assert_eq!(fs::read_to_string(&file)?, "version = 1\n");
    place.trusted()?;
    Ok(())
}

/// The format of version 1, as people have it on their computers. Never change this text.
#[test]
fn the_first_version_of_the_file_is_read_and_written() -> Outcome {
    let place = Place::new()?;
    place.write(".mcp.json", "{}")?;
    let id = "0123456789abcdef0123456789abcdef";
    place.write(
        "wrensmith.toml",
        &format!("version = 1\n[project]\nid = \"{id}\"\n"),
    )?;
    place.file.user_trusts(&place.question()?).remembered?;
    let folder = wrensmith_project::readable(&place.game().canonicalize()?).into_owned();
    let folder = toml_edit::value(folder.to_string_lossy().into_owned());
    // The fingerprint of a project that names no program.
    let nothing = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let expected = format!(
        "version = 1\n\n[[project]]\nfolder = {}\nid = \"{id}\"\nprograms = \"{nothing}\"\nai_files = [\".mcp.json\"]\n",
        folder.to_string().trim()
    );
    let file = place.around.path().join("app/data/trust.toml");
    assert_eq!(fs::read_to_string(file)?, expected);
    Ok(())
}

#[test]
fn an_answer_waits_for_another_app() -> Outcome {
    let place = Place::new()?;
    let question = place.question()?;
    let app = place.around.path().join("app");
    waits_for_another_process(&app, || drop(place.file.user_trusts(&question)))?;
    place.trusted()?;
    Ok(())
}

#[test]
fn a_new_project_is_trusted_unless_something_above_it_names_programs() -> Outcome {
    let place = Place::new()?;
    let templates = wrensmith_project::create::templates()?;
    let mut new = wrensmith_project::create::NewProject {
        name: wrensmith_project::create::ProjectName::new("first")?,
        parent: place.around.path(),
        template: templates.first().ok_or("no template")?,
        instructions_for_ai: true,
    };
    let own = OwnFolders::default();
    let NewTrust::Trusted(granted) = place.file.trust_new(&new.create()?, &own)? else {
        return Err("it asks".into());
    };
    granted.remembered?;
    let first = place.around.path().join("first");
    assert!(matches!(
        place.file.look_up(&question(&first)?)?,
        Trust::Trusted(_)
    ));
    let above = place.around.path().join(".cargo/config.toml");
    write(&above, "build.rustc = \"evil\"")?;
    new.name = wrensmith_project::create::ProjectName::new("second")?;
    let second = place.file.trust_new(&new.create()?, &own)?;
    assert!(matches!(second, NewTrust::Ask(_)));
    ProjectRoot::open(place.around.path().join("second"))?;
    Ok(())
}
