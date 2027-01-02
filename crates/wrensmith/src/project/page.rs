// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::StyledExt;
use gpui_kit::component::v_flex;
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollHandle, Styled, Subscription, Window, rems,
};

use super::{
    BuildGame, CloseProject, Project, RunGame, ShowProjectFolder, StopBuild, StopGame,
    StopTrusting, TakeLibraryBack, UpdateLibrary, close, library,
};
use crate::messages;
use crate::panels::documents::Open;
use crate::pieces::{muted, text};
use crate::projects;
use crate::scenes::open::send_typed;
use crate::window::reading;

/// The panel about the game: its build, and what to know.
pub(super) struct Page {
    pub(super) project: Entity<Project>,
    focus: FocusHandle,
    /// The words of Cargo stay at their end while new ones come.
    pub(super) words_of_cargo: ScrollHandle,
    _changes: Subscription,
}

impl Page {
    pub(super) fn new(project: Entity<Project>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            _changes: cx.observe(&project, |_, _, cx| cx.notify()),
            project,
            focus: cx.focus_handle(),
            words_of_cargo: ScrollHandle::new(),
        }
    }
}

impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Lets a window with a project run the commands of that project, when they can do something.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    let this = project.read(cx);
    let (is_busy, is_playing) = (this.is_busy(), this.is_playing());
    let can_build = this.agreed.is_some() && !is_busy && !is_playing && !this.saves_first();
    let is_trusted = this.agreed.is_some();
    let of = |project: &Entity<Project>| project.clone();
    let folder = this.root().folder().to_owned();
    let mut element = element
        .on_action(move |_: &ShowProjectFolder, _, cx| messages::show_file(folder.clone(), cx))
        .on_action(|_: &CloseProject, window, cx| close(window, cx));
    if can_build {
        let builds = of(project);
        element = element.on_action(move |_: &BuildGame, _, cx| {
            builds.update(cx, super::Project::start_build);
        });
        let project = of(project);
        element = element.on_action(move |_: &RunGame, window, cx| {
            super::Project::run_game(&project, window, cx);
        });
    }
    if is_playing || this.saves_first() {
        let project = of(project);
        element = element.on_action(move |_: &StopGame, _, cx| {
            project.update(cx, super::Project::stop_game);
        });
    }
    if is_busy {
        let project = of(project);
        element = element.on_action(move |_: &StopBuild, _, cx| {
            project.update(cx, super::Project::stop_build);
        });
    }
    if this.library.older().is_some() {
        let project = of(project);
        element = element.on_action(move |_: &UpdateLibrary, window, cx| {
            library::ask(&project, window, cx);
        });
    }
    if this.library.can_go_back() {
        let project = of(project);
        element = element.on_action(move |_: &TakeLibraryBack, window, cx| {
            // The page says what became of it.
            window.dispatch_action(Box::new(Open { tab: "game".into() }), cx);
            project.update(cx, Project::take_library_back);
        });
    }
    if is_trusted {
        let project = of(project);
        element = element.on_action(move |_: &StopTrusting, window, cx| {
            // What a person only typed so far belongs to their work.
            let scenes = project.read(cx).engine.read(cx).scenes().clone();
            drop(send_typed(&scenes, Some(window), cx));
            project.update(cx, super::Project::stop_trusting);
        });
    }
    element
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let project = self.project.read(cx);
        let folder = projects::folder_words(project.root().folder(), cx);
        let name = project.name();
        let notes = project.notes(&self.project, cx);
        let card = self.card(cx);
        let page = v_flex()
            .id("project")
            .test_support()
            .track_focus(&self.focus)
            .p_6()
            .child(
                v_flex()
                    .w_full()
                    .max_w(rems(40.))
                    .mx_auto()
                    .gap_4()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(text("name", name).text_xl().font_semibold())
                            .child(muted("folder", folder, cx)),
                    )
                    .child(card)
                    .children(notes),
            );
        reading::page(page, window, cx)
    }
}
