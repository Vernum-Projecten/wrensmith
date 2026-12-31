// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions over a real connection, with both sides in this process and no graphics card.

mod copy;
mod drawing;
mod edits;

use std::fs;
use std::path::Path;
use std::time::Instant;

use bevy::app::App;
use wrensmith_link::app::{AskError, Engine};
use wrensmith_link::engine::{FromApp, Link};
use wrensmith_link::message::{
    AnswerFileChange, CameraMove, ChangeView, CloseProject, CloseScene, CopyThings, EditScene,
    FileAnswer, ForgetWork, GoToStep, HandleSpace, HelperKind, KeepWork, ListSteps, ListThings,
    LoadScene, LookAtScene, MoveCamera, MoveThings, OpenProject, PathInProject, Position,
    ProjectFolder, Question, ReadSelection, ReadThing, ReadView, Redo, Refusal, SaveScene,
    SceneAuthor, SceneCommand, SceneEdit, SceneFile, SceneText, Select, SelectHow, SelectWhat,
    Shading, ThingHolder, ThingMove, ThingNumber, Undo, UnsavedEdits, ViewChange, ViewSide,
    WorkFolder,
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

    /// Works until the engine saw that another program changed the file.
    fn wait_for_the_change(&mut self) {
        let start = Instant::now();
        let is_seen = |app: &App| {
            let scenes = app.world().resource::<Scenes>();
            scenes
                .get(&scene())
                .is_some_and(|it| it.state().file == SceneFile::Changed)
        };
        while !is_seen(&self.app) {
            assert!(start.elapsed() < LONG, "the change is never seen");
            disk::work(self.app.world_mut());
            round(&mut self.app);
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
            let is_busy = self.app.world().resource::<Questions>().is_busy()
                || !self.app.world().resource::<disk::Disk>().is_idle();
            still = if draws || is_busy { 0 } else { still + 1 };
        }
        Ok((pictures, answer.wait()))
    }
}

fn edit(edit: SceneEdit) -> EditScene {
    EditScene {
        scene: scene(),
        command: SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture: None,
        },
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
fn a_question_that_only_reads_or_saves_draws_nothing() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut asker = asks_about(around.path())?;
    let folder = WorkFolder::new(around.path().canonicalize()?.join("work"))?;
    let name = Some(SceneText::from("Gate"));
    asker.pictures(edit(SceneEdit::Rename { thing: DOOR, name }))?;
    let draws = [
        asker.pictures(ReadView {})?,
        asker.pictures(ReadSelection { scene: scene() })?,
        asker.pictures(LookAtScene { scene: scene() })?,
        asker.pictures(ListThings {
            scene: scene(),
            of: ThingHolder::Top,
            from: 0,
            most: 9,
        })?,
        asker.pictures(ReadThing {
            scene: scene(),
            thing: DOOR,
        })?,
        asker.pictures(CopyThings {
            scene: scene(),
            things: vec![DOOR],
        })?,
        asker.pictures(ListSteps {
            scene: scene(),
            from: 0,
            most: 9,
        })?,
        asker.pictures(KeepWork { folder })?,
        asker.pictures(ForgetWork { scene: scene() })?,
        // The first one writes the file.
        asker.pictures(SaveScene { scene: scene() })?,
        asker.pictures(SaveScene { scene: scene() })?,
    ];
    assert_eq!(draws, [0; 11]);
    assert!(fs::read_to_string(around.path().join(desk::SCENE))?.contains("Gate"));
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
    let by = ThingMove::Move(Position::new(1.0, 0.0, 0.0).ok_or("a place")?);
    note(
        "MoveThings",
        asker.pictures(MoveThings {
            scene: scene(),
            things: vec![DOOR],
            by,
            space: HandleSpace::World,
            author: SceneAuthor::Person,
        }),
    )?;
    let gone = SceneEdit::Remove { things: vec![DOOR] };
    note("EditScene", asker.pictures(edit(gone)))?;
    note("Undo", asker.pictures(Undo { scene: scene() }))?;
    note("Redo", asker.pictures(Redo { scene: scene() }))?;
    let first = GoToStep {
        scene: scene(),
        step: None,
    };
    note("GoToStep", asker.pictures(first))?;
    asker.pictures(Redo { scene: scene() })?;
    // The person has unsaved edits, so the engine asks which of the two counts.
    fs::write(around.path().join(desk::SCENE), "#Gate\n")?;
    asker.wait_for_the_change();
    let answer = FileAnswer::TakeFile;
    note(
        "AnswerFileChange",
        asker.pictures(AnswerFileChange {
            scene: scene(),
            answer,
        }),
    )?;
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
