// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Each question gets one answer, an error or a time limit.

use std::error::Error;
use std::time::Duration;

use wrensmith_link::app::{AskError, Engine, Gone, MOST_QUESTIONS, News, Pending, Pulse};
use wrensmith_link::message::{
    Done, End, Event, ForgetScene, Input, Leaving, Loaded, OpenProject, PathInProject,
    ProjectFolder, Refusal, ShowScene, Text,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

use crate::stand_in::{hear, meet, within};
use crate::{LONG, Outcome};

/// A project. The engine of these tests knows its scenes only by name.
pub(crate) struct Game {
    root: ProjectRoot,
    _folder: tempfile::TempDir,
}

impl Game {
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let root = ProjectRoot::open(folder.path())?;
        Ok(Self {
            root,
            _folder: folder,
        })
    }

    pub(crate) fn open(&self, engine: &Engine) -> Pending<Done> {
        let folder = trusted(&self.root);
        engine.ask(OpenProject { folder }, LONG)
    }
}

pub(crate) fn show(engine: &Engine, name: &str, limit: Duration) -> Pending<Loaded> {
    let piece = ShowScene {
        scene: scene(name),
        version: 1,
        at: 0,
        more: 0,
        piece: Vec::new().into(),
    };
    engine.ask(piece, limit)
}

pub(crate) fn scene(name: &str) -> PathInProject {
    name.to_owned().try_into().expect("a simple name")
}

#[test]
fn a_project_and_its_scene_open_and_the_engine_ends_in_good_order() -> Outcome {
    let game = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    // Several at once, without waiting for the one before.
    let early = show(&engine, "one.bsn", LONG);
    let opened = game.open(&engine);
    let loaded = show(&engine, "one.bsn", LONG);
    let missing = show(&engine, "broken.bsn", LONG);
    let forgotten = engine.ask(
        ForgetScene {
            scene: scene("two.bsn"),
        },
        LONG,
    );
    assert_eq!(missing.wait(), Err(Refusal::SceneNotFound.into()));
    assert_eq!(forgotten.wait(), Err(Refusal::SceneNotOpen.into()));
    assert_eq!(loaded.wait(), Ok(Loaded::new(false)));
    assert_eq!(opened.wait(), Ok(Done::new()));
    assert_eq!(early.wait(), Err(Refusal::NoProject.into()));

    let ended = within(LONG, engine.ask(End {}, LONG)).ok_or("in time")?;
    assert_eq!(ended, Ok(Done::new()));
    let News::Gone { how, state } = hear(&engine)? else {
        return Err("the engine left".into());
    };
    assert_eq!(how, Gone::Left(Leaving::Asked));
    assert_eq!(state.reached(), Some(&scene("one.bsn")));
    assert!(process.finish()?.success());
    Ok(())
}

#[test]
fn a_question_that_takes_too_long_is_taken_back() -> Outcome {
    let game = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    let short = show(&engine, "long.bsn", Duration::from_millis(20));
    assert_eq!(short.wait(), Err(AskError::TimedOut));
    assert_eq!(
        (process.hear()?, process.hear()?),
        ("loading".into(), "cancelled".into())
    );

    let dropped = show(&engine, "long.bsn", LONG);
    assert_eq!(process.hear()?, "loading");
    drop(dropped);
    assert_eq!(process.hear()?, "cancelled");
    // The engine goes on with the next one.
    assert_eq!(
        show(&engine, "one.bsn", LONG).wait(),
        Ok(Loaded::new(false))
    );
    let long = scene("long.bsn");
    assert!(engine.state().suspects().all(|scene| *scene != long));
    Ok(())
}

#[test]
fn a_project_that_is_taken_back_in_time_leaves_the_old_one_open() -> Outcome {
    let game = Game::new()?;
    let other = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    show(&engine, "one.bsn", LONG).wait()?;
    let busy = show(&engine, "long.bsn", LONG);
    assert_eq!(process.hear()?, "loading");
    // The engine still works on the scene, so it cannot begin with this.
    drop(other.open(&engine));
    drop(busy);
    // An answer to something later, so the engine has said all about the others.
    let later = engine.ask(
        ForgetScene {
            scene: scene("two.bsn"),
        },
        LONG,
    );
    assert_eq!(later.wait(), Err(Refusal::SceneNotOpen.into()));
    assert_eq!(engine.state().reached(), Some(&scene("one.bsn")));
    Ok(())
}

#[test]
fn too_many_questions_are_refused_here_and_not_there() -> Outcome {
    let game = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    let long = show(&engine, "long.bsn", LONG);
    assert_eq!(process.hear()?, "loading");
    let more: Vec<_> = (0..MOST_QUESTIONS)
        .map(|_| show(&engine, "one.bsn", LONG))
        .collect();
    drop(long);
    let answers: Vec<_> = more.into_iter().map(Pending::wait).collect();
    let (last, others) = answers.split_last().ok_or("answers")?;
    assert_eq!(*last, Err(AskError::TooMany));
    assert!(others.iter().all(Result::is_ok), "{others:?}");
    Ok(())
}

#[test]
fn what_the_engine_tells_arrives_in_order() -> Outcome {
    let (engine, process) = meet(Pulse::default())?;
    let texts: Vec<_> = (0..200).map(|number| format!("problem {number}")).collect();
    // The stand-in may tell 256 things before the app takes one.
    for text in &texts {
        let text = Text::new(text.clone())?;
        engine.input(Input::Text { text });
    }
    for expected in &texts {
        let News::Event(Event::Problem {
            text, file: None, ..
        }) = hear(&engine)?
        else {
            return Err("a problem".into());
        };
        assert_eq!(text.as_str(), expected);
    }
    let text = Text::new("leave")?;
    engine.input(Input::Text { text });
    let News::Gone { how, .. } = hear(&engine)? else {
        return Err("the engine left".into());
    };
    assert_eq!(how, Gone::Left(Leaving::NoGraphics));
    assert_eq!(engine.news(), None);
    assert!(process.finish()?.success());
    Ok(())
}

#[test]
fn an_app_that_lets_go_ends_the_engine() -> Outcome {
    let (engine, process) = meet(Pulse::default())?;
    drop(engine);
    assert_eq!(process.hear()?, "Left");
    assert!(process.finish()?.success());
    Ok(())
}

fn trusted(root: &ProjectRoot) -> ProjectFolder {
    let mark = FolderMark::of(root.folder(), false).expect("a folder with a mark");
    ProjectFolder::new(root.folder(), mark).expect("a complete path")
}
