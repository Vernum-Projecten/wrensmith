// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions over a real connection, with both sides in this process and no graphics card.

mod copy;
mod drawing;
mod values;

use std::fs;
use std::path::Path;
use std::time::Instant;

use bevy::app::App;
use wrensmith_link::app::{AskError, Engine};
use wrensmith_link::engine::{FromApp, Link};
use wrensmith_link::message::{
    CameraMove, ChangeView, CloseProject, CloseScene, EditScene, HelperKind, LoadScene, MoveCamera,
    OpenProject, PathInProject, ProjectFolder, Question, ReadSelection, ReadView, Refusal,
    SaveScene, SceneAuthor, SceneCommand, SceneEdit, Select, SelectHow, SelectWhat, Shading,
    ThingNumber, Undo, UnsavedEdits, ViewChange, ViewSide,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

use super::{Questions, work};
use crate::desk::{self, LONG, Outcome, both_sides, scene};
use crate::disk;
use crate::pace::tests::{engine, round};
use crate::scene::{Files, Scenes};

fn hear(link: &Link, app: &mut App) -> Outcome {
    match link.next_within(LONG) {
        Some(FromApp::Asked(asked)) => app.world_mut().resource_mut::<Questions>().add(asked),
        other => return Err(format!("no question, but {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_question_that_was_taken_back_while_it_waited_changes_nothing() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut app = desk::app();
    let project = ProjectRoot::open(around.path())?;
    app.world().resource::<Files>().open(project);
    let (editor, link) = both_sides(around.path())?;
    let closing = editor.ask(CloseProject::default(), LONG);
    hear(&link, &mut app)?;
    drop(closing);
    let missing = PathInProject::try_from("assets/none.bsn".to_owned())?;
    // It is behind the news that the first one was taken back, so the engine knows that now.
    let loading = editor.ask(LoadScene { scene: missing }, LONG);
    hear(&link, &mut app)?;
    let start = Instant::now();
    while app.world().resource::<Questions>().is_busy() {
        assert!(start.elapsed() < LONG, "no end");
        work(app.world_mut());
        app.update();
    }
    let answer = loading.wait();
    assert_eq!(answer, Err(AskError::Refused(Refusal::SceneNotFound)));
    Ok(())
}

/// A whole engine without a graphics card, and the app that asks it.
struct Asker {
    app: App,
    editor: Engine,
    link: Link,
}

impl Asker {
    fn in_project(around: &Path) -> Outcome<Self> {
        let app = engine();
        app.world()
            .resource::<Files>()
            .open(ProjectRoot::open(around)?);
        let (editor, link) = both_sides(around)?;
        Ok(Self { app, editor, link })
    }

    /// Works until the view shows what another program wrote. Returns how many pictures that costs.
    fn wait_for_the_file(&mut self, text: &str) -> usize {
        let (start, mut pictures) = (Instant::now(), 0);
        let is_there = |app: &App| {
            let scenes = app.world().resource::<Scenes>();
            let opened = scenes.get(&scene());
            opened.is_some_and(|opened| opened.scene.document().write() == text)
        };
        loop {
            disk::work(self.app.world_mut());
            let is_there = is_there(&self.app);
            pictures += usize::from(round(&mut self.app));
            if is_there {
                return pictures;
            }
            assert!(start.elapsed() < LONG, "the change is never seen");
        }
    }

    /// Asks something, and returns how many pictures the view draws until it rests again.
    fn pictures<Q: Question>(&mut self, question: Q) -> Outcome<usize> {
        let (pictures, answer) = self.asks(question)?;
        answer.map_err(|why| format!("{}: {why:?}", Q::NAME))?;
        Ok(pictures)
    }

    /// Asks something, and returns the answer too.
    fn asks<Q: Question>(&mut self, question: Q) -> Outcome<(usize, Result<Q::Answer, AskError>)> {
        let answer = self.editor.ask(question, LONG);
        hear(&self.link, &mut self.app)?;
        let (start, mut pictures, mut still) = (Instant::now(), 0, 0);
        while still < 5 {
            assert!(start.elapsed() < LONG, "{} never rests", Q::NAME);
            disk::work(self.app.world_mut());
            work(self.app.world_mut());
            let draws = round(&mut self.app);
            pictures += usize::from(draws);
            let is_busy = self.app.world().resource::<Questions>().is_busy();
            still = if draws || is_busy { 0 } else { still + 1 };
        }
        Ok((pictures, answer.wait()))
    }
}

/// Makes a project with one scene, and opens it in the view.
fn asks_about(around: &Path) -> Outcome<Asker> {
    fs::create_dir_all(around.join("assets"))?;
    let place = "bevy_transform::components::transform::Transform";
    fs::write(around.join(desk::SCENE), format!("#Door {place}\n"))?;
    let mut asker = Asker::in_project(around)?;
    assert!(asker.pictures(LoadScene { scene: scene() })? > 0);
    Ok(asker)
}

fn open_project(around: &Path) -> Outcome<OpenProject> {
    let project = ProjectRoot::open(around)?;
    let mark = FolderMark::of(project.folder(), false).ok_or("a folder without a mark")?;
    Ok(OpenProject {
        folder: ProjectFolder::new(project.folder(), mark)?,
        unsaved: UnsavedEdits::ThrowAway,
    })
}

const DOOR: ThingNumber = ThingNumber(1);

#[test]
fn a_question_that_only_reads_draws_nothing() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut asker = asks_about(around.path())?;
    let draws = [
        asker.pictures(ReadView {})?,
        asker.pictures(ReadSelection { scene: scene() })?,
    ];
    assert_eq!(draws, [0; 2]);
    Ok(())
}

/// The app has the scenes, their lists of undo and their files. Its own questions about them never come here.
#[test]
fn the_engine_edits_and_saves_nothing() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut asker = asks_about(around.path())?;
    let file = around.path().join(desk::SCENE);
    let before = fs::read_to_string(&file)?;
    let scene = scene();
    let command = SceneCommand {
        name: None,
        author: SceneAuthor::Person,
        edits: vec![SceneEdit::Remove { things: vec![DOOR] }],
        gesture: None,
    };
    let edit = EditScene {
        scene: scene.clone(),
        command,
    };
    let refused = AskError::Refused(Refusal::NotUnderstood);
    let (pictures, edited) = asker.asks(edit)?;
    assert_eq!((pictures, edited.err()), (0, Some(refused.clone())));
    let (pictures, undone) = asker.asks(Undo {
        scene: scene.clone(),
    })?;
    assert_eq!((pictures, undone.err()), (0, Some(refused.clone())));
    let (pictures, saved) = asker.asks(SaveScene { scene })?;
    assert_eq!((pictures, saved.err()), (0, Some(refused)));
    assert_eq!(fs::read_to_string(&file)?, before);
    Ok(())
}

/// Nothing asks for these pictures in the name of the question. What it changes has to do that.
#[test]
fn each_question_that_changes_something_to_see_draws_it() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut asker = asks_about(around.path())?;
    let mut draws = Vec::new();
    let mut note = |name, pictures: Outcome<usize>| -> Outcome {
        draws.push((name, pictures? > 0));
        Ok(())
    };
    let shading = ViewChange::Shading(Shading::Unlit);
    let grid = ViewChange::Helper {
        kind: HelperKind::Grid,
        shown: false,
    };
    for change in [shading, grid] {
        let changes = vec![change];
        note("ChangeView", asker.pictures(ChangeView { changes }))?;
    }
    let what = SelectWhat::Things(vec![DOOR]);
    let how = SelectHow::Only;
    let scene_of = scene();
    note(
        "Select",
        asker.pictures(Select {
            scene: scene_of,
            what,
            how,
        }),
    )?;
    let to = CameraMove::Side(ViewSide::Top);
    note("MoveCamera", asker.pictures(MoveCamera { to }))?;
    let text = "#Gate\n";
    fs::write(around.path().join(desk::SCENE), text)?;
    note("a changed file", Ok(asker.wait_for_the_file(text)))?;
    let unsaved = UnsavedEdits::ThrowAway;
    note(
        "CloseScene",
        asker.pictures(CloseScene {
            scene: scene(),
            unsaved,
        }),
    )?;
    note("LoadScene", asker.pictures(LoadScene { scene: scene() }))?;
    note("CloseProject", asker.pictures(CloseProject { unsaved }))?;
    asker.pictures(open_project(around.path())?)?;
    asker.pictures(LoadScene { scene: scene() })?;
    // The scene of the project before goes out of the view.
    note("OpenProject", asker.pictures(open_project(around.path())?))?;
    let missing: Vec<_> = draws.iter().filter(|(_, draws)| !draws).collect();
    assert!(missing.is_empty(), "{missing:?}");
    Ok(())
}
