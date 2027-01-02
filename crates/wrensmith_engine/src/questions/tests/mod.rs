// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions over a real connection, with both sides in this process and no graphics card.

mod copy;
mod curves;
mod drawing;
mod folder;
mod kinds;
mod values;

use std::path::Path;
use std::time::Instant;

use bevy::app::App;
use wrensmith_link::app::{AskError, Engine};
use wrensmith_link::engine::{FromApp, Link};
use wrensmith_link::message::{
    CameraMove, ChangeView, CloseProject, HelperKind, MoveCamera, OpenProject, ProjectFolder,
    Question, ReadSelection, ReadView, Select, SelectHow, SelectWhat, Shading, ShowScene,
    ThingNumber, ViewChange, ViewSide,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

use copy::{Held, TRANSFORM, names};

use super::{Questions, work};
use crate::desk::{self, LONG, Outcome, Room, both_sides, scene};
use crate::pace::tests::{engine, round};
use crate::scene::{self, Files};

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
    // It is behind the news that the first one was taken back, so the engine knows that now. Without a project it would
    // be refused.
    let piece = Held::new("#Door")?.pieces().remove(0);
    let showing = editor.ask(piece, LONG);
    hear(&link, &mut app)?;
    let start = Instant::now();
    while app.world().resource::<Questions>().is_busy() {
        assert!(start.elapsed() < LONG, "no end");
        work(app.world_mut());
        app.update();
    }
    assert!(!showing.wait()?.is_empty);
    Ok(())
}

/// Dropping an answer takes the question back, and the next question gets its own.
#[test]
fn a_question_that_was_taken_back_does_not_hold_up_the_next() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    for name in ["One", "Two"] {
        let scene = Held::new(&format!("#{name} {TRANSFORM}"))?;
        desk.take_back(scene.pieces().remove(0));
    }
    Held::new(&format!("#Last {TRANSFORM}"))?.show(&mut desk)?;
    assert_eq!(names(&mut desk), ["Last"]);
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
            scene::tell_about_the_folder(self.app.world_mut());
            work(self.app.world_mut());
            let draws = round(&mut self.app);
            pictures += usize::from(draws);
            let is_busy = self.app.world().resource::<Questions>().is_busy();
            still = if draws || is_busy { 0 } else { still + 1 };
        }
        Ok((pictures, answer.wait()))
    }
}

/// Opens a project, and a scene in the view.
fn asks_about(around: &Path) -> Outcome<Asker> {
    let mut asker = Asker::in_project(around)?;
    assert!(asker.pictures(door()?)? > 0);
    Ok(asker)
}

/// A scene with a door, in one piece.
fn door() -> Outcome<ShowScene> {
    Ok(Held::new(&format!("#Door {TRANSFORM}\n"))?
        .pieces()
        .remove(0))
}

fn open_project(around: &Path) -> Outcome<OpenProject> {
    let project = ProjectRoot::open(around)?;
    let mark = FolderMark::of(project.folder(), false).ok_or("a folder without a mark")?;
    Ok(OpenProject {
        folder: ProjectFolder::new(project.folder(), mark)?,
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

/// The app takes nothing from news with an older number, so a refused question needs its number too.
#[test]
fn the_view_says_which_question_it_had_last() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut asker = asks_about(around.path())?;
    let to = CameraMove::Side(ViewSide::Top);
    asker.pictures(MoveCamera { to, number: 6 })?;
    let (_, state) = asker.asks(ReadView {})?;
    assert_eq!(state?.after, 6);
    let changes = vec![ViewChange::Shading(Shading::Wireframe)];
    let (_, refused) = asker.asks(ChangeView { changes, number: 7 })?;
    assert!(matches!(refused, Err(AskError::Refused(_))), "{refused:?}");
    let (_, state) = asker.asks(ReadView {})?;
    assert_eq!(state?.after, 7);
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
        note(
            "ChangeView",
            asker.pictures(ChangeView { changes, number: 0 }),
        )?;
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
    note("MoveCamera", asker.pictures(MoveCamera { to, number: 0 }))?;
    note("CloseProject", asker.pictures(CloseProject::default()))?;
    asker.pictures(open_project(around.path())?)?;
    asker.pictures(door()?)?;
    // The scene of the project before goes out of the view.
    note("OpenProject", asker.pictures(open_project(around.path())?))?;
    let missing: Vec<_> = draws.iter().filter(|(_, draws)| !draws).collect();
    assert!(missing.is_empty(), "{missing:?}");
    Ok(())
}
