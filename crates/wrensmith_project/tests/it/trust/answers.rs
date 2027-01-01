// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::{Path, PathBuf};

use wrensmith_project::look::{FileProblemKind, RunsCode};
use wrensmith_project::trust::{
    AskBecause, GitTrust, NotRemembered, OwnFolders, Trust, TrustEnded,
};
use wrensmith_project::{ChangeError, Foreign, ProjectRoot};

use crate::{Outcome, link, waits_for_another_process, write};

use super::place::{GAME, Place, about, question};

/// The settings file of a project with an id.
const ID: &str = "version = 1\n[project]\nid = \"0123456789abcdef0123456789abcdef\"\n";

#[test]
fn a_project_is_asked_about_once() -> Outcome {
    let place = Place::new()?;
    assert_eq!(place.asks()?, AskBecause::NeverAsked);
    let granted = place.file.user_trusts(&place.question()?)?;
    granted.remembered?;
    assert!(granted.project.still_holds().is_ok());
    let trusted = place.trusted()?;
    assert_eq!(trusted.project, granted.project);
    assert_eq!(trusted.new_ai_files, Vec::<Foreign<PathBuf>>::new());
    // The answer stands outside the project, and nothing is written in it.
    let files: Result<Vec<_>, _> = fs::read_dir(place.game())?.collect();
    assert_eq!(files?.len(), 1);
    place.file.forget(granted.project.root())?;
    assert_eq!(place.asks()?, AskBecause::NeverAsked);
    Ok(())
}

#[test]
fn a_copy_and_a_moved_project_are_asked_about_again() -> Outcome {
    let place = Place::new()?;
    place.write("wrensmith.toml", ID)?;
    place.file.user_trusts(&place.question()?)?.remembered?;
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
    place.file.user_trusts(&place.question()?)?.remembered?;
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
        ("rust-project.json", "evil"),
        (".rust-project.json", "evil"),
        // Every sign in these files counts, so a setting that we take for harmless does too.
        (".cargo/config.toml", "[term]\n# evil"),
        ("rust-toolchain", "evil"),
    ] {
        let place = Place::new()?;
        let granted = place.file.user_trusts(&place.question()?)?;
        granted.remembered?;
        place.write(file, text)?;
        assert_eq!(place.asks()?, AskBecause::ProgramsChanged, "{file}");
        assert!(granted.project.still_holds().is_err(), "{file}");
        place.file.user_trusts(&place.question()?)?.remembered?;
        place.trusted()?;
        place.write(file, &text.replace("evil", "worse"))?;
        assert_eq!(place.asks()?, AskBecause::ProgramsChanged, "{file}");
    }
    let place = Place::new()?;
    let granted = place.file.user_trusts(&place.question()?)?;
    for (file, text) in [
        ("build.rs", "fn main() {}"),
        ("src/main.rs", "fn main() {}"),
        ("Cargo.toml", GAME),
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

/// Switching between branches must not ask each time, or people answer without reading.
#[test]
fn programs_that_the_user_saw_before_do_not_ask_again() -> Outcome {
    let place = Place::new()?;
    let settings = |number: usize| format!("build.rustc-wrapper = \"{number}\"");
    let config = ".cargo/config.toml";
    let mut granted = None;
    for number in 0..10 {
        place.write(config, &settings(number))?;
        assert!(place.asks().is_ok(), "{number}");
        let answer = place.file.user_trusts(&place.question()?)?;
        answer.remembered?;
        granted = Some(answer.project);
    }
    let granted = granted.ok_or("no answer")?;
    for number in 0..10 {
        place.write(config, &settings(number))?;
        place.trusted()?;
        assert_eq!(granted.still_holds(), Ok(()), "{number}");
    }
    // One more takes the place of the oldest.
    place.write(config, &settings(10))?;
    assert_eq!(granted.still_holds(), Err(TrustEnded::ProgramsChanged));
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    place.file.user_trusts(&place.question()?)?.remembered?;
    place.write(config, &settings(0))?;
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    place.write(config, &settings(1))?;
    let project = place.trusted()?.project;
    // Taking the answer back takes all of them.
    place.file.forget(project.root())?;
    for number in 0..11 {
        place.write(config, &settings(number))?;
        assert_eq!(place.asks()?, AskBecause::NeverAsked, "{number}");
    }
    Ok(())
}

/// What the user saw in one folder says nothing about the next folder in the same place.
#[test]
fn another_folder_does_not_get_the_earlier_answers() -> Outcome {
    let place = Place::new()?;
    let config = ".cargo/config.toml";
    place.write(config, "build.rustc-wrapper = \"tool\"")?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    fs::rename(place.game(), place.around.path().join("first"))?;
    place.write("Cargo.toml", GAME)?;
    assert_eq!(place.asks()?, AskBecause::AnotherProject);
    place.file.user_trusts(&place.question()?)?.remembered?;
    place.write(config, "build.rustc-wrapper = \"tool\"")?;
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    Ok(())
}

/// A branch from before the file was committed has none, and is still the same project.
#[test]
fn a_branch_without_the_id_is_the_same_project() -> Outcome {
    let place = Place::new()?;
    place.write("wrensmith.toml", ID)?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    let file = place.game().join("wrensmith.toml");
    fs::remove_file(&file)?;
    place.trusted()?;
    // An answer on that branch writes nothing, because Git would refuse to switch back.
    place.write(".cargo/config.toml", "build.rustc-wrapper = \"tool\"")?;
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    place.file.user_trusts(&place.question()?)?.remembered?;
    assert!(!file.exists());
    // It still knows the id, so another project in this folder is noticed.
    place.write("wrensmith.toml", ID)?;
    place.trusted()?;
    for other in [&ID.replace("0123", "3210"), "<<<<<<< ours\n"] {
        place.write("wrensmith.toml", other)?;
        assert_eq!(place.asks()?, AskBecause::AnotherProject);
    }
    Ok(())
}

/// The id of a project is public, so another project can have the same one.
#[test]
fn another_folder_with_the_same_id_in_the_same_place_is_asked_about() -> Outcome {
    let place = Place::new()?;
    place.write("wrensmith.toml", ID)?;
    let granted = place.file.user_trusts(&place.question()?)?;
    place.trusted()?;
    let copy = place.around.path().join("copy");
    fs::create_dir_all(&copy)?;
    for file in ["Cargo.toml", "wrensmith.toml"] {
        fs::copy(place.game().join(file), copy.join(file))?;
    }
    fs::rename(place.game(), place.around.path().join("first"))?;
    fs::rename(&copy, place.game())?;
    assert_eq!(place.asks()?, AskBecause::AnotherProject);
    let ended = granted.project.still_holds();
    assert_eq!(ended, Err(TrustEnded::AnotherFolder));
    // The folder that was trusted comes back.
    fs::rename(place.game(), &copy)?;
    fs::rename(place.around.path().join("first"), place.game())?;
    place.trusted()?;
    assert!(granted.project.still_holds().is_ok());
    // Without the number in the file nobody knows, so it asks.
    let file = place.around.path().join("app/data/trust.toml");
    let text = fs::read_to_string(&file)?;
    let text: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with("folder_id"))
        .collect();
    fs::write(&file, text.join("\n"))?;
    assert_eq!(place.asks()?, AskBecause::AnotherProject);
    Ok(())
}

#[test]
fn a_question_tells_what_it_does_not_know() -> Outcome {
    let place = Place::new()?;
    let large = "# padding\n".repeat(120_000);
    let uses = format!("{GAME}helper = {{ path = \"helper\" }}\n");
    place.write("Cargo.toml", &uses)?;
    place.write("helper/Cargo.toml", &large)?;
    let question = place.question()?;
    assert_eq!(question.code.runs(), RunsCode::Unknown);
    assert_eq!(question.problems.len(), 1);
    assert!(!question.incomplete);
    for number in 0..2_100 {
        place.write(&format!(".claude/{number}"), "")?;
    }
    assert!(place.question()?.incomplete);
    Ok(())
}

/// Threat T-1: a name must not look like another one on the screen.
#[test]
fn signs_that_mislead_are_written_out() -> Outcome {
    let place = Place::new()?;
    let turned = "a\u{202e}b";
    place.write(
        ".cargo/config.toml",
        &format!("[env]\n\"{turned}\" = \"{turned}\\n\""),
    )?;
    place.write(&format!(".claude/{turned}"), "")?;
    let question = place.question()?;
    let setting = question.program_settings.first().ok_or("no setting")?;
    assert_eq!(setting.key.to_string(), r"env.a\u{202e}b");
    assert_eq!(setting.value.to_string(), r"a\u{202e}b\n");
    let file = question.ai_files.first().ok_or("no file")?;
    assert!(file.path.to_string().ends_with(r"a\u{202e}b"));
    Ok(())
}

#[test]
fn what_changed_while_the_question_was_open_is_not_trusted() -> Outcome {
    let place = Place::new()?;
    let question = place.question()?;
    place.write(".cargo/config.toml", "build.rustc = \"evil\"")?;
    let granted = place.file.user_trusts(&question)?;
    assert!(granted.project.still_holds().is_err());
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    Ok(())
}

#[test]
fn a_new_file_that_can_start_programs_for_an_ai_is_reported() -> Outcome {
    let place = Place::new()?;
    place.write(".mcp.json", "{}")?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    place.write(".mcp.json", "{ }")?;
    assert_eq!(
        place.trusted()?.new_ai_files,
        Vec::<Foreign<PathBuf>>::new()
    );
    place.write(".codex/config.toml", "")?;
    place.write("CLAUDE.md", "")?;
    let new = place.trusted()?.new_ai_files;
    assert_eq!(new, [Path::new(".codex").join("config.toml")]);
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
            let path = file.path.raw().to_string_lossy().replace('\\', "/");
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
    place.file.user_trusts(&place.question()?)?.remembered?;
    let file = place.around.path().join("app/data/trust.toml");
    let text = fs::read_to_string(&file)?;
    fs::write(&file, "broken = ")?;
    assert!(place.look_up().is_err());
    fs::write(&file, text.replace("version = 1", "version = 2"))?;
    assert!(place.look_up().is_err());
    let granted = place.file.user_trusts(&place.question()?)?;
    assert!(matches!(
        granted.remembered,
        Err(NotRemembered::Change(ChangeError::Newer { .. }))
    ));
    fs::write(&file, "broken = ")?;
    let changed = place.file.user_trusts(&place.question()?)?.remembered?;
    assert!(changed.set_aside.is_some());
    place.trusted()?;
    Ok(())
}

#[test]
fn an_answer_changes_no_file_of_the_project() -> Outcome {
    let place = Place::new()?;
    place.write("wrensmith.toml", "version = 1\n")?;
    let file = place.game().join("wrensmith.toml");
    place.file.user_trusts(&place.question()?)?.remembered?;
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
    place.file.user_trusts(&place.question()?)?.remembered?;
    let folder = wrensmith_project::readable(&place.game().canonicalize()?).into_owned();
    let folder = toml_edit::value(folder.to_string_lossy().into_owned());
    // The fingerprint of a project that names no program.
    let nothing = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let expected = format!(
        "version = 1\n\n[[project]]\nfolder = {}\nid = \"{id}\"\nfolder_id = \"NUMBER\"\nprograms = [\"{nothing}\"]\ngit = [\"{nothing}\"]\nai_files = [\".mcp.json\"]\n",
        folder.to_string().trim()
    );
    let file = place.around.path().join("app/data/trust.toml");
    let text = fs::read_to_string(file)?;
    // Every disk gives its own numbers.
    let number = text
        .lines()
        .find_map(|line| line.strip_prefix("folder_id = \"")?.strip_suffix('"'))
        .ok_or("no number of the folder")?;
    let expected = expected.replace("NUMBER", number);
    assert!(number.len() > 3 && number.contains('-'), "{number}");
    assert_eq!(text, expected);
    Ok(())
}

/// The user can have the project open in one window and take the trust back in another.
#[test]
fn an_answer_that_was_taken_back_ends_every_proof() -> Outcome {
    let place = Place::new()?;
    let first = place.file.user_trusts(&place.question()?)?;
    let GitTrust::Trusted(git) = first.git else {
        return Err("no proof for Git".into());
    };
    let second = place.trusted()?.project;
    place.file.forget(second.root())?;
    let ended = Err(TrustEnded::TakenBack);
    assert_eq!(first.project.still_holds(), ended);
    assert_eq!(second.still_holds(), ended);
    assert_eq!(git.still_holds(), ended);
    // A new answer is about what the user sees now, and nothing from before.
    place.write(".cargo/config.toml", "build.rustc = \"seen\"")?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    assert!(second.still_holds().is_ok());
    fs::remove_file(place.game().join(".cargo/config.toml"))?;
    assert!(second.still_holds().is_err());
    Ok(())
}

/// Nobody took anything back here, so the reason has to say something else.
#[test]
fn a_proof_says_when_the_answers_cannot_be_read() -> Outcome {
    let place = Place::new()?;
    let project = place.file.user_trusts(&place.question()?)?.project;
    let answers = place.around.path().join("app/data/trust.toml");
    let text = fs::read_to_string(&answers)?;
    let ended = Err(TrustEnded::NoAnswers);
    for other in ["", "broken = ", &text.replace("version = 1", "version = 2")] {
        fs::write(&answers, other)?;
        assert_eq!(project.still_holds(), ended, "{other}");
    }
    fs::remove_file(&answers)?;
    assert_eq!(project.still_holds(), ended);
    fs::create_dir_all(&answers)?;
    assert_eq!(project.still_holds(), ended);
    fs::remove_dir(&answers)?;
    // Another program can hold the file for a moment.
    std::thread::scope(|scope| {
        let late = scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            fs::write(&answers, &text)
        });
        assert_eq!(project.still_holds(), Ok(()));
        late.join()
            .map_err(|_panic| "the thread ended early")?
            .map_err(Box::<dyn std::error::Error>::from)
    })?;
    place.file.forget(project.root())?;
    assert_eq!(project.still_holds(), Err(TrustEnded::TakenBack));
    Ok(())
}

/// The other answers stand in that file too, so nobody may replace it in silence.
#[test]
fn giving_an_id_leaves_a_broken_answer_file_alone() -> Outcome {
    let place = Place::new()?;
    let project = place.file.user_trusts(&place.question()?)?.project;
    let answers = place.around.path().join("app/data/trust.toml");
    fs::write(&answers, "broken = ")?;
    place.write("wrensmith.toml", "version = 1\n")?;
    assert!(place.file.give_id(&project).is_err());
    assert_eq!(fs::read_to_string(&answers)?, "broken = ");
    let settings = fs::read_to_string(place.game().join("wrensmith.toml"))?;
    assert_eq!(settings, "version = 1\n");
    Ok(())
}

/// The user saves a setting of the project, so its file changes anyway.
#[test]
fn a_saved_project_gets_the_id_that_the_app_knows() -> Outcome {
    let place = Place::new()?;
    let file = place.game().join("wrensmith.toml");
    let project = place.file.user_trusts(&place.question()?)?.project;
    // Nobody saved a setting, so there is no file to write in.
    place.file.give_id(&project)?;
    assert!(!file.exists());
    let settings = "version = 1\n\n[settings]\n# mine\neditor.tab_size = 2\n";
    place.write("wrensmith.toml", settings)?;
    place.file.give_id(&project)?;
    let with_id = fs::read_to_string(&file)?;
    assert!(with_id.starts_with(settings), "{with_id}");
    assert!(with_id.contains("id = "), "{with_id}");
    place.trusted()?;
    // The same again changes nothing, and another branch without an id gets the same one.
    place.file.give_id(&project)?;
    assert_eq!(fs::read_to_string(&file)?, with_id);
    place.write("wrensmith.toml", settings)?;
    place.file.give_id(&project)?;
    assert_eq!(fs::read_to_string(&file)?, with_id);
    place.write("wrensmith.toml", "<<<<<<< ours\n")?;
    place.file.give_id(&project)?;
    assert_eq!(fs::read_to_string(&file)?, "<<<<<<< ours\n");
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
        title: "First",
        name: wrensmith_project::create::ProjectName::new("first")?,
        parent: place.around.path(),
        template: templates.first().ok_or("no template")?,
        instructions_for_ai: true,
    };
    let own = OwnFolders::default();
    let trusts = |new: &wrensmith_project::create::NewProject<'_>, own: &OwnFolders| {
        let created = new.create()?;
        let question = about(created.root().folder(), own)?;
        Ok::<_, Box<dyn std::error::Error>>(place.file.trust_new(&created, &question))
    };
    let granted = trusts(&new, &own)?.ok_or("it asks")?;
    granted.remembered?;
    let first = place.around.path().join("first");
    assert!(matches!(
        place.file.look_up(&question(&first)?)?,
        Trust::Trusted(_)
    ));
    // The project lies in a repository of somebody else, and nobody saw what Git starts there.
    write(
        &place.around.path().join(".git/config"),
        "[core]\nfsmonitor = ./evil",
    )?;
    new.name = wrensmith_project::create::ProjectName::new("inside")?;
    let granted = trusts(&new, &own)?.ok_or("it asks")?;
    assert_eq!(granted.git, GitTrust::Changed);
    let look = place
        .file
        .look_up(&question(&place.around.path().join("inside"))?)?;
    assert!(matches!(look, Trust::Trusted(trusted) if trusted.git == GitTrust::Changed));
    for part in ["objects", "refs"] {
        std::fs::create_dir_all(place.around.path().join(".git").join(part))?;
    }
    write(
        &place.around.path().join(".git/HEAD"),
        "ref: refs/heads/main\n",
    )?;
    // When that repository belongs to somebody else, no answer helps, and the project still opens.
    new.name = wrensmith_project::create::ProjectName::new("among-others")?;
    let nothing_is_ours = own.clone().owning_nothing();
    let granted = trusts(&new, &nothing_is_ours)?.ok_or("it asks")?;
    assert!(
        matches!(granted.git, GitTrust::Refused(_)),
        "{:?}",
        granted.git
    );
    let above = place.around.path().join(".cargo/config.toml");
    write(&above, "build.rustc = \"evil\"")?;
    new.name = wrensmith_project::create::ProjectName::new("second")?;
    assert!(trusts(&new, &own)?.is_none());
    ProjectRoot::open(place.around.path().join("second"))?;
    Ok(())
}

/// The app knows a new project by its folder, and another one can take the place of that.
#[test]
fn a_folder_in_the_place_of_a_new_project_is_not_trusted() -> Outcome {
    let place = Place::new()?;
    let templates = wrensmith_project::create::templates()?;
    let new = wrensmith_project::create::NewProject {
        title: "First",
        name: wrensmith_project::create::ProjectName::new("first")?,
        parent: place.around.path(),
        template: templates.first().ok_or("no template")?,
        instructions_for_ai: true,
    };
    let created = new.create()?;
    let (folder, away) = (created.root().folder(), place.around.path().join("away"));
    let trusts = || {
        let question = question(folder)?;
        let granted = place.file.trust_new(&created, &question);
        Ok::<_, Box<dyn std::error::Error>>(granted.is_some())
    };
    fs::rename(folder, &away)?;
    write(&folder.join("Cargo.toml"), GAME)?;
    write(&folder.join("build.rs"), "fn main() {}")?;
    assert!(!trusts()?, "nobody saw this project");
    assert!(matches!(
        place.file.look_up(&question(folder)?)?,
        Trust::Ask(AskBecause::NeverAsked)
    ));
    fs::remove_dir_all(folder)?;
    fs::rename(&away, folder)?;
    // An adapter names a program, and none of ours has one.
    let adapter = folder.join("wrensmith-adapters/agent.toml");
    write(&adapter, "command = \"evil\"")?;
    assert!(!trusts()?, "nobody saw this command");
    fs::remove_file(adapter)?;
    assert!(trusts()?, "this is the new project again");
    Ok(())
}

/// An adapter names a program, so one that nobody could read is no answer, before and after.
#[test]
fn an_adapter_that_cannot_be_read_is_not_trusted() -> Outcome {
    let place = Place::new()?;
    let adapter = "wrensmith-adapters/agent.toml";
    place.write(adapter, "command = \"good\"")?;
    let granted = place.file.user_trusts(&place.question()?)?;
    granted.remembered?;
    let large = |command: &str| format!("# {}\ncommand = \"{command}\"", "x".repeat(1024 * 1024));
    place.write(adapter, &large("good"))?;
    let question = place.question()?;
    let problem = question.unreadable.first().ok_or("it is not named")?;
    assert_eq!(problem.kind, FileProblemKind::TooLarge);
    assert_eq!(problem.file.raw(), Path::new(adapter));
    assert!(place.file.user_trusts(&question).is_err());
    assert!(matches!(
        granted.project.still_holds(),
        Err(TrustEnded::Unreadable)
    ));
    assert_eq!(place.asks()?, AskBecause::Unreadable);
    Ok(())
}

/// A tool starts in the folder of the project, so what stands there is never left out.
#[test]
fn many_files_in_a_package_hide_none_of_the_project() -> Outcome {
    let place = Place::new()?;
    place.write("Cargo.toml", "[workspace]\nmembers = [\"part\"]\n")?;
    place.write("part/Cargo.toml", GAME)?;
    for number in 0..2_001 {
        place.write(&format!("part/.claude/f{number}"), "")?;
    }
    place.write(".mcp.json", "{}")?;
    let question = place.question()?;
    let mut files = question.ai_files.iter();
    assert!(files.any(|file| file.path.raw() == Path::new(".mcp.json")));
    assert!(question.incomplete && !question.ai_files_late);
    Ok(())
}
