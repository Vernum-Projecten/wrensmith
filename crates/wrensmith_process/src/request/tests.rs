// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use wrensmith_project::look::look_at;
use wrensmith_project::trust::{OwnFolders, TrustFile, TrustQuestion, TrustedProject};
use wrensmith_project::{Build, Folders, Foreign, PathError, ProjectRoot};

use super::program::Which;
use super::*;

thread_local! {
    /// Goes away with the thread of the test.
    static AROUND: tempfile::TempDir = tempfile::tempdir().expect("a folder");
}

/// The one project of a test.
fn root() -> ProjectRoot {
    let folder = AROUND.with(|around| around.path().join("game"));
    std::fs::create_dir_all(&folder).expect("a folder");
    ProjectRoot::open(folder).expect("a folder")
}

/// Trusts a project, as somebody who pressed the button. The answer is kept beside it.
fn trusted(root: &ProjectRoot) -> TrustedProject {
    let beside = root.folder().parent().expect("a folder").join("app data");
    let look = look_at(root.folder()).expect("a folder");
    let question = TrustQuestion::about(&look, &OwnFolders::default());
    let file = TrustFile::new(&Folders::inside(&beside, Build::Release));
    file.user_trusts(&question)
        .expect("readable settings")
        .project
}

fn agreed(shown: impl IntoIterator<Item = ProjectCommand>) -> TrustProof {
    TrustProof::user_agreed_to(&trusted(&root()), shown)
}

fn full() -> PathBuf {
    wrensmith_project::readable(root().folder()).into_owned()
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
    assert!(Word::path(&full()).is_ok());
}

#[test]
fn a_name_of_a_project_is_never_an_option() {
    for name in ["", "-", "-c", "--upload-pack=evil"] {
        let name = Foreign::<String>::from(name);
        assert_eq!(Word::name(&name), Err(RequestError::LooksLikeAnOption));
        let word = Word::behind("refs/heads/", &name);
        assert_eq!(
            word.as_os_str().to_str(),
            Some(&*format!("refs/heads/{}", name.raw()))
        );
    }
    let name = Foreign::<String>::from("feature/night -c");
    let word = Word::name(&name).expect("an ordinary name");
    assert_eq!(word.as_os_str(), "feature/night -c");
}

#[test]
fn a_program_of_the_system_has_a_full_path() {
    for short in ["xcrun", "../bin/xcrun", ""] {
        let refused = Program::of_the_system(Path::new(short));
        assert_eq!(refused, Err(RequestError::NotAbsolute(short.into())));
    }
    let program = Program::of_the_system(&full()).unwrap();
    assert_eq!(program.which(), &Which::At(full()));
}

#[test]
fn a_command_of_a_project_starts_after_the_user_agreed_to_it() -> Result<(), NotTrusted> {
    let proof = agreed([command("agent")]);
    let start = command("agent").trusted(&proof)?;
    assert_eq!(start.decided_by(), DecidedBy::TrustedProject);
    assert_eq!(start.program.which(), &Which::Named("agent".into()));
    Ok(())
}

/// The proof is about one project, so it cannot carry a command of another one.
#[test]
fn agreeing_to_one_project_says_nothing_about_another() -> std::io::Result<()> {
    let place = tempfile::tempdir()?;
    let folder = place.path().join("other");
    std::fs::create_dir_all(&folder)?;
    let other = ProjectRoot::open(&folder).map_err(std::io::Error::other)?;
    let proof = TrustProof::user_agreed_to(&trusted(&other), [command("agent")]);
    assert!(matches!(
        command("agent").trusted(&proof),
        Err(NotTrusted::NotAgreed)
    ));
    Ok(())
}

#[test]
fn a_command_that_changed_after_the_question_does_not_start() -> std::io::Result<()> {
    let proof = agreed([command("agent")]);
    let other_argument =
        ProjectCommand::from_project(&root(), "agent".into(), vec!["--slow".into()], Vec::new());
    let copy = tempfile::tempdir()?;
    let copy = ProjectRoot::open(copy.path()).map_err(std::io::Error::other)?;
    let other_project = ProjectCommand::from_project(
        &copy,
        "agent".into(),
        vec!["--fast".into()],
        vec![("MODE".into(), "test".into())],
    );
    for changed in [command("other"), other_argument, other_project] {
        assert!(matches!(
            changed.trusted(&proof),
            Err(NotTrusted::NotAgreed)
        ));
    }
    Ok(())
}

/// The link is only the way to the project, and the commands run in the same folder.
#[cfg(unix)]
#[test]
fn a_project_that_is_opened_through_a_link_does_not_ask_again() -> std::io::Result<()> {
    let place = tempfile::tempdir()?;
    let (game, other, link) = (
        place.path().join("game"),
        place.path().join("other"),
        place.path().join("link"),
    );
    std::fs::create_dir_all(&game)?;
    std::fs::create_dir_all(&other)?;
    std::os::unix::fs::symlink(&game, &link)?;
    let trust = |folder: &Path| -> std::io::Result<TrustedProject> {
        Ok(trusted(
            &ProjectRoot::open(folder).map_err(std::io::Error::other)?,
        ))
    };
    let agent = |folder: &Path| -> std::io::Result<ProjectCommand> {
        let root = ProjectRoot::open(folder).map_err(std::io::Error::other)?;
        Ok(ProjectCommand::from_project(
            &root,
            "agent".into(),
            Vec::new(),
            Vec::new(),
        ))
    };
    let proof = TrustProof::user_agreed_to(&trust(&game)?, [agent(&game)?]);
    assert!(agent(&link)?.trusted(&proof).is_ok());
    let proof = TrustProof::user_agreed_to(&trust(&link)?, [agent(&link)?]);
    assert!(agent(&game)?.trusted(&proof).is_ok());

    // A link that leads to another folder now is another project.
    std::fs::remove_file(&link)?;
    std::os::unix::fs::symlink(&other, &link)?;
    assert!(matches!(
        agent(&link)?.trusted(&proof),
        Err(NotTrusted::NotAgreed)
    ));
    Ok(())
}

#[test]
fn a_program_of_a_project_is_a_name_or_a_file_inside_it() {
    let which = |program: &str| {
        let proof = agreed([command(program)]);
        command(program)
            .trusted(&proof)
            .map(|start| start.program.which().clone())
    };
    let at = |inside: &str| Which::At(full().join(inside));
    let tool = Path::new("no-tools").join("agent");
    let tool = tool.to_str().expect("text");
    assert!(matches!(which("no-tools/agent"), Ok(found) if found == at(tool)));
    assert!(matches!(which("./no-agent"), Ok(found) if found == at("no-agent")));
    let absolute = full().join("agent").display().to_string();
    for outside in ["../agent", "tools/../../agent", "", "..", &absolute] {
        assert!(
            matches!(which(outside), Err(NotTrusted::OutsideProject(_))),
            "{outside}"
        );
    }
}

/// Threat T-10: a link in a project cannot lead out of it.
#[cfg(unix)]
#[test]
fn a_link_does_not_lead_out_of_the_project() -> std::io::Result<()> {
    let place = tempfile::tempdir()?;
    let game = place.path().join("game");
    std::fs::create_dir_all(game.join("crates"))?;
    std::os::unix::fs::symlink(place.path(), game.join("out"))?;
    let root = ProjectRoot::open(&game).map_err(std::io::Error::other)?;

    let project = trusted(&root);
    let folder = Folder::inside_project(&project, Path::new("crates"));
    assert_eq!(
        folder.map_err(std::io::Error::other)?.path(),
        root.folder().join("crates")
    );
    for outside in ["out", "out/other", "..", "/usr"] {
        assert!(
            matches!(
                Folder::inside_project(&project, Path::new(outside)),
                Err(PathError::Outside(_))
            ),
            "{outside}"
        );
    }
    let command =
        || ProjectCommand::from_project(&root, "out/agent".into(), Vec::new(), Vec::new());
    let proof = TrustProof::user_agreed_to(&project, [command()]);
    assert!(matches!(
        command().trusted(&proof),
        Err(NotTrusted::OutsideProject(_))
    ));
    Ok(())
}

#[test]
fn a_file_of_a_project_is_named_in_full() -> Result<(), PathError> {
    let file = root().resolve("--no-option.blend")?;
    let expected = full().join("--no-option.blend");
    assert_eq!(Word::in_project(&file).as_os_str(), expected.as_os_str());
    Ok(())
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

/// Everything here can hold a key, so none of it shows in a log.
#[test]
fn values_never_show_in_a_debug_text() {
    let secret = UserChoice::made_by_the_user("sk-secret".to_owned());
    let word = Word::chosen(secret.clone());
    let start = Start::new(Program::named("agent"), Folder::project(&trusted(&root())))
        .set("KEY", word.clone())
        .argument(word.clone());
    let command = ProjectCommand::from_project(
        &root(),
        "agent".into(),
        vec!["sk-secret".into()],
        vec![("KEY".into(), "sk-secret".into())],
    );
    let proof = agreed([command.clone()]);
    let shown = format!("{secret:?} {word:?} {start:?} {command:?} {proof:?}");
    assert!(!shown.contains("sk-secret"), "{shown}");
}
