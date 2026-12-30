// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every argument arrives as it was, and no shell reads it.

use wrensmith_process::{
    FindError, Folder, Program, ProjectCommand, Start, StartError, TrustProof, UserChoice, Word,
};

use wrensmith_project::ProjectRoot;

use crate::support::{Answer, App, HELPER, LONG, all_said, trusted};

/// Arguments that a shell or `cmd.exe` would change.
pub(crate) const HARD: [&str; 18] = [
    "",
    " ",
    "two words",
    "\"quoted\"",
    "one\"quote",
    "it's",
    "a & calc",
    "&calc.exe",
    "a|b>c<d",
    "%PATH%",
    "%cd:~,1%",
    "$HOME `id` $(id)",
    "!x!^y",
    "*?[a]",
    r"back\slash\",
    r#"slash\"quote"#,
    "é 日本 🎮",
    "--option=;,=",
];

#[test]
fn hard_arguments_arrive_as_they_were() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("arguments"))
        .arguments(HARD.map(Word::fixed));
    let running = programs.start(start)?;
    let arrived = all_said(&running);
    assert_eq!(arrived.split_terminator('\0').collect::<Vec<_>>(), HARD);
    Ok(())
}

#[test]
fn a_folder_and_a_program_can_have_a_hard_name() -> Answer {
    let app = App::new()?;
    let folder = app.path("my & game 'é'");
    std::fs::create_dir_all(&folder)?;
    let copy = folder.join(format!("tool & é{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(HELPER, &copy)?;
    let programs = app.open()?;
    let start = Start::new(
        Program::chosen(UserChoice::made_by_the_user(copy.display().to_string())),
        Folder::project(&trusted(&app, &folder)?),
    )
    .argument(Word::fixed("code"))
    .argument(Word::number(7));
    let ended = programs.start(start)?.wait(LONG);
    assert_eq!(ended, Some(wrensmith_process::Ended::Code(7)));
    Ok(())
}

#[test]
fn an_argument_with_a_zero_byte_is_refused() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("a\0b"));
    assert!(matches!(programs.start(start), Err(StartError::Argument)));
    Ok(())
}

#[test]
fn a_missing_folder_or_program_is_said() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let nowhere = app.path("nowhere");
    let start = Start::new(Program::named("cargo"), Folder::elsewhere(&nowhere)?);
    assert!(
        matches!(programs.start(start), Err(StartError::NoFolder(folder)) if folder == nowhere)
    );
    let start = app.start("a-tool-that-nobody-has")?;
    assert!(matches!(
        programs.start(start),
        Err(StartError::Find(FindError::NotInPath(_)))
    ));
    Ok(())
}

#[test]
fn a_command_of_a_trusted_project_runs() -> Answer {
    let app = App::new()?;
    let game = app.path("game");
    std::fs::create_dir_all(game.join("tools"))?;
    let project = ProjectRoot::open(&game)?;
    let tool = format!("tools/agent{}", std::env::consts::EXE_SUFFIX);
    std::fs::copy(HELPER, game.join(&tool))?;
    let command = || {
        ProjectCommand::from_project(
            &project,
            tool.clone(),
            vec!["code".into(), "5".into()],
            vec![],
        )
    };
    let proof = TrustProof::user_agreed_to(&trusted(&app, &game)?, [command()]);
    let programs = app.open()?;
    let running = programs.start(command().trusted(&proof)?)?;
    assert_eq!(running.wait(LONG), Some(wrensmith_process::Ended::Code(5)));
    Ok(())
}
