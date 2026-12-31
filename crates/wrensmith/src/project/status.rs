// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the bars of the window say about the project: its game, its build and its problems.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Icon, Sizable};
use gpui_kit::{
    App, Context, Entity, IntoElement, Render, SharedString, Styled, Subscription, Window, div,
};
use wrensmith_project::trust::TrustEnded;

use super::{Project, RunGame, Stage, StopGame, problems, words};
use crate::bars::{self, Spot, StatusWords};
use crate::language::Text;
use crate::pieces::WithTip;
use crate::projects;
use crate::theme::TextSizes;

/// One part of a bar.
#[derive(Clone, Copy)]
enum Part {
    Game,
    Build,
    Errors,
    Warnings,
}

struct Status {
    part: Part,
    /// Nothing in the start screen.
    project: Option<Entity<Project>>,
    _changes: Option<[Subscription; 2]>,
}

pub(super) fn add(cx: &mut App) {
    for (spot, part) in [
        (Spot::Game, Part::Game),
        (Spot::Work, Part::Build),
        (Spot::Errors, Part::Errors),
        (Spot::Warnings, Part::Warnings),
    ] {
        bars::add(
            spot,
            move |window, cx: &mut Context<Status>| {
                let project = projects::of_window(window, cx);
                let changes = project
                    .as_ref()
                    .map(|project| problems::observe(project, cx));
                Status {
                    part,
                    project,
                    _changes: changes,
                }
            },
            cx,
        );
    }
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(project) = &self.project else {
            return div().into_any_element();
        };
        let project = project.read(cx);
        match self.part {
            Part::Game => game(project, cx).into_any_element(),
            Part::Build => match build(project) {
                Some(words) => StatusWords::new("build-status", words).into_any_element(),
                None => div().into_any_element(),
            },
            Part::Errors => count(
                "errors-count",
                IconName::CircleX,
                Text::new("problems.errors").count(problems::count(project, cx).0, &[]),
            )
            .into_any_element(),
            Part::Warnings => count(
                "warnings-count",
                IconName::TriangleAlert,
                Text::new("problems.warnings").count(problems::count(project, cx).1, &[]),
            )
            .into_any_element(),
        }
    }
}

/// Runs the game, or stops the one that runs.
fn game(project: &Project, cx: &App) -> Button {
    let look = |button: Button, name: Text| button.ghost().small().accessibility_label(name);
    if project.is_playing() {
        let button = look(
            Button::new("bar-stop").icon(IconName::Square),
            Text::new("game.stop"),
        );
        let button = match project.why_not(&StopGame) {
            None => button.with_tip(Text::new("game.stop")),
            reason => button.off_because(reason),
        };
        return button.on_click(|_, window, cx| window.dispatch_action(Box::new(StopGame), cx));
    }
    let reason = project.why_not(&RunGame);
    let button = look(
        Button::new("bar-run").icon(match reason {
            Some(_) => Icon::new(IconName::Play),
            None => Icon::new(IconName::Play).text_color(cx.theme().success),
        }),
        Text::new("game.run"),
    );
    let button = match reason {
        None => button.with_tip(Text::new("game.run")),
        reason => button.off_because(reason),
    };
    button.on_click(|_, window, cx| window.dispatch_action(Box::new(RunGame), cx))
}

fn build(project: &Project) -> Option<SharedString> {
    match project.gone() {
        Some(TrustEnded::Closed) => return Some(Text::new("project.closed").into()),
        Some(_) => return Some(Text::new("project.away").into()),
        None => {}
    }
    Some(match project.stage() {
        Stage::Checking => Text::new("build.title.checking").into(),
        Stage::Building(running) => words::progress(&running.progress),
        Stage::Playing(_) => Text::new("game.title.runs").into(),
        Stage::Crashed(_) => Text::new("game.title.crashed").into(),
        Stage::Failed(_) => Text::new("build.title.failed").into(),
        Stage::Unheard => Text::new("build.title.unheard").into(),
        Stage::PartsMissing => Text::new("build.title.parts_missing").into(),
        Stage::NotStarted(_) => Text::new("build.title.not_started").into(),
        Stage::NotTrusted(_) => Text::new("build.title.not_trusted").into(),
        Stage::Stopped => Text::new("build.title.stopped").into(),
        Stage::Built | Stage::GameNotStarted(_) => return None,
    })
}

/// Shows a number of problems. A click goes to them.
fn count(id: &'static str, icon: IconName, words: SharedString) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .text_small()
        .icon(icon)
        .label(words.clone())
        .accessibility_label(words)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(problems::open()), cx))
}
