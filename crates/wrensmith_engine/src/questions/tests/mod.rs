// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions over a real connection, with both sides in this process and no graphics card.

mod edits;

use std::fmt::Debug;
use std::fs;
use std::path::Path;
use std::time::Instant;

use bevy::app::App;
use wrensmith_link::app::{AskError, Engine};
use wrensmith_link::engine::{FromApp, Link};
use wrensmith_link::message::{
    ChangeView, CloseProject, CopyThings, EditScene, ForgetWork, KeepWork, ListSteps, ListThings,
    LoadScene, LookAtScene, PathInProject, Question, ReadSelection, ReadThing, ReadView, Refusal,
    SaveScene, SceneAuthor, SceneCommand, SceneEdit, SceneText, Select, SelectHow, SelectWhat,
    Shading, ThingHolder, ThingNumber, Undo, ViewChange, WorkFolder,
};
use wrensmith_project::ProjectRoot;

use super::{Questions, work};
use crate::desk::{self, LONG, Outcome, both_sides, scene};
use crate::disk;
use crate::pace::tests::{engine, round};
use crate::scene::Files;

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

    /// Asks something, and returns how many pictures the view draws until it rests again.
    fn pictures<Q: Question>(&mut self, question: Q) -> Outcome<usize>
    where
        Q::Answer: Debug,
    {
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
        answer
            .wait()
            .map_err(|why| format!("{}: {why:?}", Q::NAME))?;
        Ok(pictures)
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

#[test]
fn only_a_question_that_can_change_the_view_draws_it_again() -> Outcome {
    let around = tempfile::tempdir()?;
    fs::create_dir_all(around.path().join("assets"))?;
    fs::write(around.path().join(desk::SCENE), "#Door\n")?;
    let mut asker = Asker::in_project(around.path())?;
    let folder = WorkFolder::new(around.path().canonicalize()?.join("work"))?;
    let door = ThingNumber(1);
    assert!(asker.pictures(LoadScene { scene: scene() })? > 0);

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
            thing: door,
        })?,
        asker.pictures(CopyThings {
            scene: scene(),
            things: vec![door],
        })?,
        asker.pictures(ListSteps {
            scene: scene(),
            from: 0,
            most: 9,
        })?,
        asker.pictures(KeepWork { folder })?,
        asker.pictures(ForgetWork { scene: scene() })?,
    ];
    assert_eq!(draws, [0; 9]);

    let grid = ChangeView {
        changes: vec![ViewChange::Shading(Shading::Unlit)],
    };
    assert!(asker.pictures(grid)? > 0);
    let select = Select {
        scene: scene(),
        what: SelectWhat::Things(vec![door]),
        how: SelectHow::Only,
    };
    assert!(asker.pictures(select)? > 0);
    let gone = SceneEdit::Remove { things: vec![door] };
    assert!(asker.pictures(edit(gone))? > 0);
    assert!(asker.pictures(Undo { scene: scene() })? > 0);
    let name = Some(SceneText::from("Gate"));
    asker.pictures(edit(SceneEdit::Rename { thing: door, name }))?;
    // The first one writes the file.
    let saves = [
        asker.pictures(SaveScene { scene: scene() })?,
        asker.pictures(SaveScene { scene: scene() })?,
    ];
    assert_eq!(saves, [0; 2]);
    assert!(fs::read_to_string(around.path().join(desk::SCENE))?.contains("Gate"));
    Ok(())
}
