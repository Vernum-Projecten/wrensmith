// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::StyledExt;
use gpui_kit::component::v_flex;
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Window,
    rems,
};

use super::{BuildGame, CloseProject, Project, ShowProjectFolder, StopBuild, StopTrusting, close};
use crate::messages;
use crate::panels::Content;
use crate::pieces::{muted, text};
use crate::projects;

/// What the window of a project shows while it has no panels: the build, and what to know.
pub(crate) struct Page {
    pub(super) project: Entity<Project>,
    focus: FocusHandle,
    /// The words of Cargo stay at their end while new ones come.
    pub(super) words_of_cargo: ScrollHandle,
    _changes: Subscription,
}

impl Page {
    pub(crate) fn build(project: Entity<Project>, cx: &mut App) -> Content {
        let view = cx.new(|cx| Self {
            _changes: cx.observe(&project, |_, _, cx| cx.notify()),
            project,
            focus: cx.focus_handle(),
            words_of_cargo: ScrollHandle::new(),
        });
        Content {
            focus: view.focus_handle(cx),
            view: view.into(),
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
    let (can_build, is_busy) = (this.agreed.is_some() && !this.is_busy(), this.is_busy());
    let is_trusted = this.agreed.is_some();
    let of = |project: &Entity<Project>| project.clone();
    let folder = this.root().folder().to_owned();
    let mut element = element
        .on_action(move |_: &ShowProjectFolder, _, cx| messages::show_file(folder.clone(), cx))
        .on_action(|_: &CloseProject, window, cx| close(window, cx));
    if can_build {
        let project = of(project);
        element = element.on_action(move |_: &BuildGame, _, cx| {
            project.update(cx, super::Project::start_build);
        });
    }
    if is_busy {
        let project = of(project);
        element = element.on_action(move |_: &StopBuild, _, cx| {
            project.update(cx, super::Project::stop_build);
        });
    }
    if is_trusted {
        let project = of(project);
        element = element.on_action(move |_: &StopTrusting, _, cx| {
            project.update(cx, super::Project::stop_trusting);
        });
    }
    element
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let project = self.project.read(cx);
        let folder = projects::folder_words(project.root().folder(), cx);
        let name = project.name();
        let notes = project.notes(&self.project, cx);
        let card = self.card(cx);
        v_flex()
            .id("project")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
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
            )
    }
}
