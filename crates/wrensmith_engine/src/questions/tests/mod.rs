// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions over a real connection, with both sides in this process and no graphics card.

mod copy;
mod edits;

use std::time::Instant;

use bevy::app::App;
use wrensmith_link::app::AskError;
use wrensmith_link::engine::{FromApp, Link};
use wrensmith_link::message::{CloseProject, LoadScene, PathInProject, Refusal};
use wrensmith_project::ProjectRoot;

use super::{Questions, work};
use crate::desk::{self, LONG, Outcome, both_sides};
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
