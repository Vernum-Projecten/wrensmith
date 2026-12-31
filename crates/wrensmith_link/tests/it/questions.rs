// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Each question gets one answer, an error or a time limit.

use std::error::Error;
use std::time::Duration;

use wrensmith_link::app::{
    AskError, Engine, Gone, LastState, MOST_QUESTIONS, News, Pending, Pulse,
};
use wrensmith_link::message::{
    CloseScene, Done, End, Event, Input, Leaving, LoadScene, Loaded, OpenProject, PathInProject,
    ProjectFolder, Refusal, Text, UnsavedEdits,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

use crate::stand_in::{hear, meet, within};
use crate::{LONG, Outcome};

/// A project with some scenes in it.
pub(crate) struct Game {
    pub(crate) root: ProjectRoot,
    _folder: tempfile::TempDir,
}

impl Game {
    pub(crate) fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        for name in [
            "one.bsn",
            "two.bsn",
            "three.bsn",
            "crash.bsn",
            "later.bsn",
            "hang.bsn",
            "long.bsn",
        ] {
            std::fs::write(folder.path().join(name), "")?;
        }
        let root = ProjectRoot::open(folder.path())?;
        Ok(Self {
            root,
            _folder: folder,
        })
    }

    pub(crate) fn path(&self, name: &str) -> PathInProject {
        let path = self.root.resolve(name).expect("a place in the project");
        PathInProject::new(&path).expect("a simple name")
    }

    pub(crate) fn open(&self, engine: &Engine) -> Pending<Done> {
        let folder = trusted(&self.root);
        engine.ask(
            OpenProject {
                folder,
                unsaved: UnsavedEdits::Keep,
            },
            LONG,
        )
    }

    /// Returns what an engine leaves behind that was asked for these scenes.
    pub(crate) fn last_state(&self, scenes: &[&str]) -> Result<LastState, Box<dyn Error>> {
        let (engine, _process) = meet(Pulse::default())?;
        self.open(&engine).let_go();
        for scene in scenes {
            self.load(&engine, scene, LONG).let_go();
        }
        Ok(engine.state())
    }

    pub(crate) fn load(&self, engine: &Engine, name: &str, limit: Duration) -> Pending<Loaded> {
        let scene = self.path(name);
        engine.ask(LoadScene { scene }, limit)
    }
}

#[test]
fn a_project_and_its_scenes_open_and_the_engine_ends_in_good_order() -> Outcome {
    let game = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    // Several at once, without waiting for the one before.
    let early = game.load(&engine, "one.bsn", LONG);
    let opened = game.open(&engine);
    let loaded = game.load(&engine, "one.bsn", LONG);
    let missing = game.load(&engine, "missing.bsn", LONG);
    let scene = game.path("two.bsn");
    let closed = engine.ask(
        CloseScene {
            scene,
            unsaved: UnsavedEdits::Keep,
        },
        LONG,
    );
    assert_eq!(missing.wait(), Err(Refusal::SceneNotFound.into()));
    assert_eq!(closed.wait(), Err(Refusal::SceneNotOpen.into()));
    assert_eq!(loaded.wait(), Ok(Loaded::new(false)));
    assert_eq!(opened.wait(), Ok(Done::new()));
    assert_eq!(early.wait(), Err(Refusal::NoProject.into()));

    let ended = within(LONG, engine.ask(End {}, LONG)).ok_or("in time")?;
    assert_eq!(ended, Ok(Done::new()));
    let News::Gone { how, state } = hear(&engine)? else {
        return Err("the engine left".into());
    };
    assert_eq!(how, Gone::Left(Leaving::Asked));
    assert_eq!(
        state
            .project()
            .map(wrensmith_link::message::ProjectFolder::path),
        Some(game.root.folder())
    );
    assert!(state.scenes().eq([&game.path("one.bsn")]));
    assert!(process.finish()?.success());
    Ok(())
}

#[test]
fn a_question_that_takes_too_long_is_taken_back() -> Outcome {
    let game = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    let short = game.load(&engine, "long.bsn", Duration::from_millis(20));
    assert_eq!(short.wait(), Err(AskError::TimedOut));
    assert_eq!(
        (process.hear()?, process.hear()?),
        ("loading".into(), "cancelled".into())
    );

    let dropped = game.load(&engine, "long.bsn", LONG);
    assert_eq!(process.hear()?, "loading");
    drop(dropped);
    assert_eq!(process.hear()?, "cancelled");
    // The engine goes on with the next one.
    assert_eq!(
        game.load(&engine, "one.bsn", LONG).wait(),
        Ok(Loaded::new(false))
    );
    let long = game.path("long.bsn");
    assert!(engine.state().suspects().all(|scene| *scene != long));
    Ok(())
}

#[test]
fn a_project_that_is_taken_back_in_time_leaves_the_old_one_open() -> Outcome {
    let game = Game::new()?;
    let other = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    game.load(&engine, "one.bsn", LONG).wait()?;
    let busy = game.load(&engine, "long.bsn", LONG);
    assert_eq!(process.hear()?, "loading");
    // The engine still works on the scene, so it cannot begin with this.
    drop(other.open(&engine));
    drop(busy);
    game.load(&engine, "two.bsn", LONG).wait()?;
    let state = engine.state();
    let project = state
        .project()
        .map(wrensmith_link::message::ProjectFolder::path);
    assert_eq!(project, Some(game.root.folder()));
    assert!(
        state
            .scenes()
            .eq([&game.path("one.bsn"), &game.path("two.bsn")])
    );
    Ok(())
}

#[test]
fn too_many_questions_are_refused_here_and_not_there() -> Outcome {
    let game = Game::new()?;
    let (engine, process) = meet(Pulse::default())?;
    game.open(&engine).wait()?;
    let long = game.load(&engine, "long.bsn", LONG);
    assert_eq!(process.hear()?, "loading");
    let more: Vec<_> = (0..MOST_QUESTIONS)
        .map(|_| game.load(&engine, "one.bsn", LONG))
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
