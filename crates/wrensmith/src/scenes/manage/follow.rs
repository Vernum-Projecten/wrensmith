// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window before a scene gets another name, when other scenes or the code have the old one.

use std::cell::Cell;

use gpui_kit::base::TestSupportExt;
use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Task, Window, div, rems,
};
use wrensmith_desk::{Project as Desk, SceneUses};
use wrensmith_link::message::PathInProject;
use wrensmith_project::scenes::InCode;

use super::{
    everything_is_in, is_renamed, is_unsure, is_unsure_code, name_of, named, named_files, reason,
};
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{WithTip, button, muted, text};
use crate::project::Project;
use crate::theme::{TextSizes, scaled};

/// A scene, and the name that it gets.
pub(super) struct Rename {
    pub(super) from: PathInProject,
    pub(super) to: PathInProject,
    pub(super) desk: Desk,
}

/// Who has the old name.
pub(super) struct Users {
    /// Nothing when nobody knows it.
    pub(super) scenes: Option<SceneUses>,
    /// Those of them that are open with work that is not saved.
    pub(super) unsaved: Vec<PathInProject>,
    /// Nothing when the look at the code took too long.
    pub(super) code: Option<InCode>,
}

impl Users {
    pub(super) fn are_none(&self) -> bool {
        let scenes = self.scenes.as_ref();
        let none = scenes.is_some_and(|uses| uses.scenes.is_empty() && !uses.is_incomplete);
        none && self.code == Some(InCode::default())
    }
}

pub(super) struct Question {
    project: Entity<Project>,
    rename: Rename,
    users: Users,
    /// Whether the scenes that use it get the new name too.
    follow: bool,
    /// Why the last try did not work.
    failed: Option<SharedString>,
    work: Option<Task<()>>,
    go: FocusHandle,
    dialog: Option<DialogId>,
}

impl Question {
    pub(super) fn open(
        project: Entity<Project>,
        rename: Rename,
        users: Users,
        window: &mut Window,
        cx: &mut App,
    ) {
        let [name, new] = [&rename.from, &rename.to].map(name_of);
        let title = Text::new("scene_file.rename.title").with(&[("name", &name), ("new", &new)]);
        let question = cx.new(|cx| Self {
            project,
            rename,
            users,
            follow: true,
            failed: None,
            work: None,
            go: cx.focus_handle(),
            dialog: None,
        });
        let buttons = cx.new(|cx| Buttons {
            _changes: cx.observe(&question, |_, _, cx| cx.notify()),
            question: question.clone(),
        });
        let (before, is_new) = (window.focused(cx), Cell::new(true));
        let shown = question.clone();
        let dialog = window.open_dialog(cx, move |dialog, window, cx| {
            if is_new.replace(false) {
                shown.read(cx).go.clone().focus(window, cx);
            }
            let (goes, stays) = (shown.clone(), shown.clone());
            dialog
                .title(title.clone())
                .width(scaled(480., cx))
                .child(shown.clone())
                .footer(buttons.clone())
                // What the disk began goes on without this window, so it stays until that is done.
                .on_cancel(move |_, _, cx| stays.read(cx).work.is_none())
                .on_close(give_back(before.clone()))
                .on_ok(move |_, window, cx| {
                    goes.update(cx, |question, cx| question.rename(window, cx));
                    // It closes when the disk is done.
                    false
                })
        });
        question.update(cx, |question, _| question.dialog = Some(dialog));
    }

    fn rename(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.work.is_some() {
            return;
        }
        let Rename { from, to, desk } = &self.rename;
        let (from, to) = (from.clone(), to.clone());
        let (desk, project, follow) = (desk.clone(), self.project.clone(), self.follow);
        self.failed = None;
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            if !everything_is_in(&project, &from, cx).await {
                // Fails when the window closed in the meantime.
                drop(this.update(cx, |this, cx| {
                    let why = Text::new("scene_file.still_changes");
                    (this.work, this.failed) = (None, Some(why.into()));
                    cx.notify();
                }));
                return;
            }
            let renamed = desk.rename_scene(from.clone(), to.clone(), follow);
            let renamed = renamed.answer().await;
            // Fails when the window closed in the meantime.
            drop(this.update_in(cx, |this, window, cx| match renamed {
                Ok(()) => {
                    if let Some(dialog) = this.dialog {
                        window.close_dialog_by_id(dialog, cx);
                    }
                    is_renamed(&this.project, &from, &to, window, cx);
                }
                Err(error) => {
                    (this.work, this.failed) = (None, Some(reason(&error)));
                    cx.notify();
                }
            }));
        }));
        cx.notify();
    }
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scenes = self.users.scenes.as_ref();
        let users = scenes.filter(|uses| !uses.scenes.is_empty());
        let users = users.map(|uses| {
            let words = Text::new("scene_file.rename.follow");
            Checkbox::new("follow")
                .label(words.with(&[("names", &named(&uses.scenes))]))
                .checked(self.follow)
                .on_change(cx.listener(|this, wants: &bool, _, cx| {
                    this.follow = *wants;
                    cx.notify();
                }))
        });
        let perhaps =
            is_unsure(scenes).then(|| text("perhaps", Text::new("scene_file.perhaps_used")));
        let unsaved = (!self.users.unsaved.is_empty()).then(|| {
            let names = named(&self.users.unsaved);
            let words = Text::new("scene_file.rename.unsaved").with(&[("names", &names)]);
            if self.follow {
                return text("unsaved", words).into_any_element();
            }
            // They keep the old name then. The room stays, so nothing below moves, and a screen reader hears nothing of it.
            // A label of GPUI Kit has this height of a line.
            let room = div().w_full().min_w_0().line_height(rems(1.25));
            let room = room.flex_shrink_0().child(words);
            room.invisible().into_any_element()
        });
        let code = self
            .users
            .code
            .as_ref()
            .filter(|code| !code.files.is_empty());
        let code = code.map(|code| {
            let files = named_files(&code.files);
            let words = Text::new("scene_file.rename.code").with(&[("files", &files)]);
            text("code", words)
        });
        let perhaps_code = is_unsure_code(self.users.code.as_ref())
            .then(|| text("perhaps-code", Text::new("scene_file.perhaps_in_code")));
        let failed = self.failed.as_ref().map(|why| {
            LiveRegion::new("failed", why.clone())
                .assertive()
                .text_color(cx.theme().danger)
        });
        v_flex()
            .id("rename-question")
            .test_support()
            .text_normal()
            .gap_4()
            .children(users)
            .children(unsaved)
            .children(perhaps)
            .children(code)
            .children(perhaps_code)
            .child(muted("back", Text::new("scene_file.rename.back"), cx))
            .children(failed)
    }
}

struct Buttons {
    question: Entity<Question>,
    _changes: Subscription,
}

impl Render for Buttons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let question = self.question.read(cx);
        let off = question.work.is_some();
        let off = off.then(|| Text::new("scene_file.works"));
        DialogFooter::new()
            .flex_wrap()
            .child(
                button("cancel", Text::new("unsaved.cancel"))
                    .off_because(off)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(Cancel), cx)),
            )
            .child(
                button("go", Text::new("things.rename"))
                    .primary()
                    .track_focus(&question.go)
                    .off_because(off)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
                    }),
            )
    }
}
