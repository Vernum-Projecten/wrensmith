// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person hears about a scene that cannot be read.

use std::fs;

use wrensmith_link::message::{LoadScene, PathInProject, Reason, ReasonCode, Refusal};
use wrensmith_project::ProjectRoot;

use super::{Outcome, Place, scene};
use crate::DeskError;
use crate::read::{find, parse, read};

fn path(text: &str) -> PathInProject {
    PathInProject::try_from(text.to_owned()).expect("a path in a project")
}

/// Returns the reason and the line of a scene that cannot be read.
fn mistake(text: &str) -> (String, Option<u32>) {
    match parse(text) {
        Err(Refusal::SceneNotReadable { problem, line, .. }) => (problem.as_str().to_owned(), line),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("it can be read"),
    }
}

#[test]
fn a_mistake_in_a_scene_has_its_line() {
    let (problem, line) = mistake("#A\n// Text\nbevy::Thing {\n    a: 1,\n    b ]\n}");
    assert!(problem.contains(']'), "{problem}");
    assert_eq!(line, Some(5));
    let (problem, line) = mistake("#A\nbevy::Thing {\n    a: 1,\n\n\n");
    assert!(problem.contains("too early"), "{problem}");
    assert_eq!(line, Some(3));
    let (_, line) = mistake("#A\n\nbevy::Thing { a: $ }");
    assert_eq!(line, Some(3));
}

#[test]
fn a_scene_that_goes_too_deep_is_refused() {
    let nested = |depth: usize| {
        let (open, close) = ("[".repeat(depth), "]".repeat(depth));
        format!("a::B {{\n v: {open}{close} }}")
            .replace('[', "(")
            .replace(']', ")")
    };
    let (problem, line) = mistake(&nested(100_000));
    assert!(problem.contains("256 brackets"), "{problem}");
    assert_eq!(line, Some(2));
    assert!(parse(&nested(200)).is_ok());
    // A type inside a type is a bracket too.
    let types = |depth: usize| format!("#A\n{}b{}", "a<".repeat(depth), ">".repeat(depth));
    let (problem, line) = mistake(&types(100_000));
    assert!(problem.contains("256 brackets"), "{problem}");
    assert_eq!(line, Some(2));
    assert!(parse(&types(200)).is_ok());
    // These brackets are only text.
    assert!(parse(&format!("#A // {}", "[".repeat(1000))).is_ok());
    assert!(parse(&format!("a::B {{ v: \"{}\" }}", "[".repeat(1000))).is_ok());
}

#[test]
fn a_scene_with_far_too_many_things_is_refused() {
    for many in ["a--", "a ", "#a--"] {
        let (problem, line) = mistake(&format!("#A\n{}", many.repeat(1_100_000)));
        assert!(problem.contains("1000000 things"), "{problem}");
        assert_eq!(line, Some(2));
    }
    // A component counts as one, whatever is in it.
    let values = "x::Y { a: b::C(d, e), f: (g, h) } --\n".repeat(300);
    assert!(parse(&values).is_ok());
}

#[test]
fn reading_a_scene_says_what_is_wrong() -> Outcome {
    let folder = tempfile::tempdir()?;
    let project = ProjectRoot::open(folder.path())?;
    fs::create_dir_all(folder.path().join("assets/folder.bsn"))?;
    fs::write(folder.path().join("assets/notes.txt"), "text")?;
    fs::write(folder.path().join("assets/binary.bsn"), b"#A\n#\xff")?;
    fs::write(folder.path().join("assets/mark.bsn"), "\u{feff}#A")?;
    let read = |name: &str| read(&find(&path(name), &project)?).map(|_| ());
    assert_eq!(read("assets/none.bsn"), Err(Refusal::SceneNotFound));
    assert_eq!(read("none/none.bsn"), Err(Refusal::SceneNotFound));
    let reason = |name| match read(name) {
        Err(Refusal::SceneNotReadable { problem, line, .. }) => (problem.as_str().to_owned(), line),
        other => panic!("{name}: {other:?}"),
    };
    assert!(reason("assets/folder.bsn").0.contains("not a file"));
    assert!(reason("assets/notes.txt").0.contains(".bsn"));
    assert_eq!(reason("assets/binary.bsn").1, Some(2));
    // It holds nothing, so it takes no room on the disk.
    let huge = fs::File::create(folder.path().join("assets/huge.bsn"))?;
    huge.set_len(3_000_000_000)?;
    assert!(reason("assets/huge.bsn").0.contains("larger than 16 MiB"));
    assert_eq!(read("assets/mark.bsn"), Ok(()));
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir()?;
        fs::write(outside.path().join("a.bsn"), "#Secret")?;
        std::os::unix::fs::symlink(outside.path(), folder.path().join("assets/link"))?;
        assert!(reason("assets/link/a.bsn").0.contains("outside"));
    }
    Ok(())
}

/// The app explains a problem in the language of the user, so it needs more than the text.
#[test]
fn a_mistake_has_a_code_and_the_names_that_belong_to_it() {
    let reason = |text: &str| match parse(text) {
        Err(Refusal::SceneNotReadable { reason, .. }) => reason,
        _ => None,
    };
    let depth = Reason::new(ReasonCode::SceneTooDeep).with("256");
    assert_eq!(reason(&format!("a::B{}", "<a".repeat(300))), Some(depth));
    let values = Reason::new(ReasonCode::TooManyValues).with("1000000");
    assert_eq!(
        reason(&format!("A({})", "1,".repeat(1_000_001))),
        Some(values)
    );
    let sign = Reason::new(ReasonCode::WrongSign).with("]");
    assert_eq!(reason("#A ]"), Some(sign));
}

/// The scene before it stays as it was, and a scene that is not read is not open.
#[test]
fn a_scene_that_cannot_be_read_closes_nothing() -> Outcome {
    let place = Place::with("#Door")?;
    let app = place.start()?;
    let bad = path("assets/bad.bsn");
    fs::write(place.file().with_file_name("bad.bsn"), "#A\nbevy::Thing {")?;
    let refused = app.ask(LoadScene { scene: bad.clone() });
    let Err(DeskError::Refused(Refusal::SceneNotReadable { line, .. })) = refused else {
        return Err(format!("{refused:?}").into());
    };
    assert_eq!(line, Some(2));
    let gone = LoadScene {
        scene: path("assets/none.bsn"),
    };
    let missing = app.ask(gone).map(drop);
    assert_eq!(missing, Err(DeskError::Refused(Refusal::SceneNotFound)));
    assert_eq!(app.text(), "#Door");
    assert!(app.ask(LoadScene { scene: scene() }).is_ok());
    Ok(())
}
