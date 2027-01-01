// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Everything that the window "Add" of the app puts into a scene.

use std::path::Path;

use wrensmith_link::app::News;
use wrensmith_link::message::{Event, ReasonCode};
use wrensmith_project::shapes;

use crate::ENGINE;
use crate::app_side::{Outcome, start, view};
use crate::project::Project;

/// Another test holds this file to what the app writes.
const ALL: &str = include_str!("../../../wrensmith/src/scenes/add/all.bsn");

#[test]
fn the_engine_knows_everything_that_a_person_can_add() -> Outcome {
    let project = Project::new()?;
    shapes::bring(&project.root()?, Path::new("assets"))?;
    project.write("assets/all.bsn", ALL)?;
    let running = start(ENGINE)?;
    let size = running.engine.input(view(320, 200, 1.0));
    running.open(&project)?;
    running.load("assets/all.bsn")?;
    running.wait_for_picture(size, |_| true)?;
    running.settle()?;
    while let Some(news) = running.news() {
        if let News::Event(Event::Problem { reason, text, .. }) = news {
            let code = reason.map(|reason| reason.code);
            // A computer without a graphics card hears that at the start.
            assert_eq!(code, Some(ReasonCode::DrawnByTheProcessor), "{text:?}");
        }
    }
    Ok(())
}
