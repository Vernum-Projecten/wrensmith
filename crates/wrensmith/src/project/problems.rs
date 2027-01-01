// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with what the compiler and the engine have to say.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use wrensmith_build::{BuildMessage, Weight};
use wrensmith_link::message::PathInProject;
use wrensmith_project::Foreign;

use super::Project;
use super::notes::older_library;
use crate::engine::Problem;
use crate::language::Text;
use crate::panels::documents::Open;
use crate::pieces::{mark, muted, text};
use crate::scenes::reasons;
use crate::theme::TextSizes;
use crate::window::reading;

/// So many messages stand in the panel. More of them help nobody.
const MOST_SHOWN: usize = 100;

/// Returns the command that goes to this panel.
pub(super) fn open() -> Open {
    Open {
        tab: "problems".into(),
    }
}

pub(super) struct Problems {
    project: Entity<Project>,
    focus: FocusHandle,
    _changes: [Subscription; 2],
}

impl Problems {
    pub(super) fn new(project: Entity<Project>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            _changes: observe(&project, cx),
            project,
            focus: cx.focus_handle(),
        }
    }
}

impl Focusable for Problems {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Problems {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let project = self.project.read(cx);
        let told = &project.build;
        let compiler: Vec<_> = told.messages.iter().take(MOST_SHOWN).collect();
        let kept = u64::try_from(compiler.len()).unwrap_or(u64::MAX);
        let hidden = (told.errors.saturating_add(told.warnings)).saturating_sub(kept);
        let mut all: Vec<Row> = compiler.into_iter().map(Row::of_the_compiler).collect();
        all.extend(Row::of_the_library(project));
        all.extend(project.engine().read(cx).problems().map(Row::of_the_engine));
        // The errors of both come first.
        all.sort_by_key(|row| !row.is_error);
        let nothing = all
            .is_empty()
            .then(|| muted("nothing", Text::new("problems.none"), cx));
        let rows = all.into_iter().enumerate();
        let rows: Vec<_> = rows.map(|(place, one)| row(place, one, cx)).collect();
        let more = (hidden > 0).then(|| {
            let words = Text::new("build.more_messages").count(hidden, &[]);
            muted("more", words, cx)
        });
        let list = v_flex()
            .id("problems")
            .test_support()
            .track_focus(&self.focus)
            .p_3()
            .gap_2()
            .children(nothing)
            .children(rows)
            .children(more);
        reading::page(list, window, cx)
    }
}

/// Draws a view again when the build or the engine of a project has something new to say.
pub(super) fn observe<V: 'static>(
    project: &Entity<Project>,
    cx: &mut Context<V>,
) -> [Subscription; 2] {
    let engine = project.read(cx).engine().clone();
    [
        cx.observe(project, |_, _, cx| cx.notify()),
        cx.observe(&engine, |_, _, cx| cx.notify()),
    ]
}

/// Counts the errors and the warnings.
pub(super) fn count(project: &Project, cx: &App) -> (u64, u64) {
    let told = &project.build;
    let of_the_library = u64::from(project.library.older().is_some());
    let mut errors = told.errors;
    let mut warnings = told.warnings.saturating_add(of_the_library);
    for problem in project.engine().read(cx).problems() {
        let kind = if problem.is_error() {
            &mut errors
        } else {
            &mut warnings
        };
        *kind = kind.saturating_add(1);
    }
    (errors, warnings)
}

struct Row {
    is_error: bool,
    words: SharedString,
    place: Option<String>,
}

impl Row {
    fn of_the_compiler(one: &BuildMessage) -> Self {
        let place = one.place.as_ref();
        Self {
            is_error: one.weight == Weight::Error,
            words: one.message.to_string().into(),
            place: place.map(|place| format!("{}:{}", place.file, place.line)),
        }
    }

    /// It stays after "Not now", because it can be why something is missing in the game.
    fn of_the_library(project: &Project) -> Option<Self> {
        let (from, to, change) = project.library.older()?;
        Some(Self {
            is_error: false,
            words: older_library(from, to),
            place: Some(Foreign::from(change.file.to_string_lossy().into_owned()).to_string()),
        })
    }

    fn of_the_engine(one: &Problem) -> Self {
        let file = one.file.as_ref().map(PathInProject::as_str);
        let file = file.or_else(|| reasons::path_outside(one));
        Self {
            is_error: one.is_error(),
            words: reasons::told(one),
            place: file.map(|file| Foreign::<String>::from(file).to_string()),
        }
    }
}

fn row(place: usize, one: Row, cx: &App) -> impl IntoElement + use<> {
    let (icon, colour, weight) = if one.is_error {
        (
            IconName::CircleX,
            cx.theme().danger,
            Text::new("build.error"),
        )
    } else {
        (
            IconName::TriangleAlert,
            cx.theme().warning,
            Text::new("build.warning"),
        )
    };
    let where_it_is = one.place.map(|place| {
        muted("place", place, cx)
            .text_small()
            .font_family(cx.theme().mono_font_family.clone())
    });
    h_flex()
        .id(("problem", place))
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .flex_shrink_0()
        .items_start()
        .gap_2()
        .child(
            div()
                .id("weight")
                .aria_label(weight)
                .role(Role::Image)
                .child(mark(icon).text_color(colour)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(text("message", one.words))
                .children(where_it_is),
        )
}
