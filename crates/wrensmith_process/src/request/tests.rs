// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use super::program::Which;
use super::*;

fn root() -> PathBuf {
    std::env::temp_dir().join("game")
}

fn command(program: &str) -> ProjectCommand {
    ProjectCommand::from_project(
        &root(),
        program.into(),
        vec!["--fast".into()],
        vec![("MODE".into(), "test".into())],
    )
}

#[test]
fn a_path_as_an_argument_has_to_be_a_full_one() {
    for option in ["--config=evil", "-c", "scene.blend", ""] {
        assert_eq!(
            Word::path(Path::new(option)),
            Err(RequestError::NotAbsolute(option.into()))
        );
    }
    assert!(Word::path(&root()).is_ok());
}

#[test]
fn a_command_of_a_project_starts_after_the_user_agreed_to_it() -> Result<(), NotTrusted> {
    let proof = TrustProof::user_agreed_to([command("agent")]);
    let start = command("agent").trusted(&proof)?;
    assert_eq!(start.decided_by(), DecidedBy::TrustedProject);
    assert_eq!(start.program.which(), &Which::Named("agent".into()));
    Ok(())
}

#[test]
fn a_command_that_changed_after_the_question_does_not_start() {
    let proof = TrustProof::user_agreed_to([command("agent")]);
    let other_argument =
        ProjectCommand::from_project(&root(), "agent".into(), vec!["--slow".into()], Vec::new());
    let other_project = ProjectCommand::from_project(
        &root().join("copy"),
        "agent".into(),
        vec!["--fast".into()],
        vec![("MODE".into(), "test".into())],
    );
    for changed in [command("other"), other_argument, other_project] {
        assert_eq!(
            changed.trusted(&proof).map(|_| ()),
            Err(NotTrusted::NotAgreed)
        );
    }
}

#[test]
fn a_program_of_a_project_is_a_name_or_a_file_inside_it() {
    let which = |program: &str| {
        let proof = TrustProof::user_agreed_to([command(program)]);
        command(program)
            .trusted(&proof)
            .map(|start| start.program.which().clone())
    };
    assert_eq!(
        which("tools/agent"),
        Ok(Which::At(root().join("tools/agent")))
    );
    assert_eq!(which("./agent"), Ok(Which::At(root().join("./agent"))));
    let absolute = root().join("agent").display().to_string();
    for outside in ["../agent", "tools/../../agent", "", ".", "..", &absolute] {
        assert_eq!(
            which(outside),
            Err(NotTrusted::OutsideProject(outside.into())),
            "{outside}"
        );
    }
}

#[test]
fn the_question_shows_everything_that_would_run() {
    let shown = ProjectCommand::from_project(
        &root(),
        "agent".into(),
        vec!["a b".into(), "safe\u{202e}\n\u{1b}[2J".into()],
        vec![("LD_PRELOAD".into(), "evil.so".into())],
    )
    .to_string();
    assert_eq!(
        shown,
        "LD_PRELOAD=\"evil.so\"\n\"agent\" \"a b\" \"safe\\u{202e}\\n\\u{1b}[2J\""
    );
}

#[test]
fn values_never_show_in_a_debug_text() {
    let secret = UserChoice::made_by_the_user("sk-secret".to_owned());
    let start = Start::new(
        Program::named("agent"),
        Folder::project(&root()).expect("a full path"),
    )
    .set("KEY", Word::chosen(secret.clone()))
    .argument(Word::chosen(secret.clone()));
    assert!(!format!("{start:?} {secret:?}").contains("sk-secret"));
    let command = ProjectCommand::from_project(
        &root(),
        "agent".into(),
        vec!["sk-secret".into()],
        vec![("KEY".into(), "sk-secret".into())],
    );
    assert!(!format!("{command:?}").contains("sk-secret"));
}

#[test]
fn a_folder_of_a_project_lies_inside_it() {
    assert!(Folder::inside_project(&root(), &root().join("crates")).is_ok());
    assert_eq!(
        Folder::inside_project(&root(), &std::env::temp_dir()),
        Err(RequestError::OutsideProject {
            folder: std::env::temp_dir(),
            project: root(),
        })
    );
}
