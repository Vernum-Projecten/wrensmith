// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The first scene of each new project, as the view shows it.

use wrensmith_link::app::News;
use wrensmith_link::message::{Event, ReasonCode};
use wrensmith_project::create::{NewProject, ProjectName, templates};

use crate::ENGINE;
use crate::app_side::{Outcome, middle, start, view};
use crate::project::Project;

#[test]
fn the_first_scene_of_each_template_is_whole_in_the_view() -> Outcome {
    for template in templates()? {
        let around = tempfile::tempdir()?;
        let made = NewProject {
            title: "Island",
            name: ProjectName::new("island")?,
            parent: around.path(),
            template: &template,
            instructions_for_ai: false,
        }
        .create()?;
        let project = Project::at(around, made.root().folder());
        let running = start(ENGINE)?;
        let size = running.engine.input(view(320, 200, 1.0));
        running.open(&project)?;
        running.load("assets/scenes/first.bsn")?;
        // A light thing stands in the middle of both, on a darker ground.
        running.wait_for_picture(size, |picture| {
            let [red, green, blue] = middle(picture);
            red > 110 && red > green && green > blue
        })?;
        running.settle()?;
        while let Some(news) = running.news() {
            if let News::Event(Event::Problem { reason, text, .. }) = news {
                let code = reason.map(|reason| reason.code);
                // A computer without a graphics card hears that at the start.
                let expected = Some(ReasonCode::DrawnByTheProcessor);
                assert_eq!(code, expected, "{}: {text:?}", template.id());
            }
        }
    }
    Ok(())
}
