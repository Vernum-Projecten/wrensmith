// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the bars of the window say about the project: its game, its build and its problems.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::{
    Action, App, Context, Entity, IntoElement, Render, SharedString, Styled, Subscription, Window,
    div,
};
use wrensmith_project::trust::TrustEnded;

use super::build::AtWork;
use super::first_build::FirstBuild;
use super::{Project, RunGame, Stage, StopGame, problems, words};
use crate::bars::{self, Spot, StatusWords};
use crate::language::Text;
use crate::pieces::{Flat, WithIcon, WithTip, bar_button};
use crate::projects;

/// One part of a bar.
#[derive(Clone, Copy)]
enum Part {
    Game,
    State,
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
        (Spot::State, Part::State),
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
        let of = project;
        let project = of.read(cx);
        match self.part {
            Part::Game => game(of, cx).into_any_element(),
            Part::State => match (state(project), project.stage()) {
                (Some(words), _) => StatusWords::new("project-state", words).into_any_element(),
                (None, Stage::Building(running)) if project.build.is_first => {
                    FirstBuild::of(running, project.build.runs_after).into_any_element()
                }
                (None, _) => div().into_any_element(),
            },
            Part::Errors => count(
                "errors-count",
                IconName::CircleX,
                Text::new("problems.errors").count(problems::count(project, cx).0, &[]),
                cx,
            )
            .into_any_element(),
            Part::Warnings => count(
                "warnings-count",
                IconName::TriangleAlert,
                Text::new("problems.warnings").count(problems::count(project, cx).1, &[]),
                cx,
            )
            .into_any_element(),
        }
    }
}

/// Runs the game, or stops the one that runs.
fn game(of: &Entity<Project>, cx: &App) -> Button {
    let why_not = |action: Box<dyn Action>| {
        let of = of.downgrade();
        move |cx: &App| of.upgrade()?.read(cx).why_not(action.as_ref())
    };
    let project = of.read(cx);
    if project.is_playing() {
        let name = Text::new("game.stop");
        return Button::new("bar-stop")
            .only_icon(IconName::Square)
            .flat(cx)
            .accessibility_label(name)
            .with_name_or_reason(name, &StopGame, why_not(Box::new(StopGame)), cx)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(StopGame), cx));
    }
    let icon = Icon::new(IconName::Play);
    let icon = match project.why_not(&RunGame) {
        Some(_) => icon,
        None => icon.text_color(cx.theme().success),
    };
    let name = Text::new("game.run");
    Button::new("bar-run")
        .only_icon(icon)
        .flat(cx)
        .accessibility_label(name)
        .with_name_or_reason(name, &RunGame, why_not(Box::new(RunGame)), cx)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(RunGame), cx))
}

/// Says what the list of background work does not say.
pub(super) fn state(project: &Project) -> Option<SharedString> {
    match project.gone() {
        Some(TrustEnded::Closed) => return Some(Text::new("project.closed").into()),
        Some(TrustEnded::TookTooLong) => return Some(Text::new("project.too_long").into()),
        Some(_) => return Some(Text::new("project.away").into()),
        None => {}
    }
    Some(match project.stage() {
        Stage::Playing(_) => Text::new("game.title.runs").into(),
        Stage::Crashed(_) => Text::new("game.title.crashed").into(),
        Stage::CutOff(AtWork::Game, _) => words::cut_off(AtWork::Game).into(),
        Stage::NotTrusted(_) => Text::new("build.title.not_trusted").into(),
        _ => return None,
    })
}

/// Shows a number of problems. A click goes to them.
fn count(id: &'static str, icon: IconName, words: SharedString, cx: &App) -> Button {
    bar_button(id, cx)
        .icon_and_words(icon, words.clone())
        .accessibility_label(words)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(problems::open()), cx))
}
