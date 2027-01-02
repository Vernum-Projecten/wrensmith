// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A project whose folder moved while it was open, and that the person opens at its new place.
//!
//! It is the same project, and its kept edits go along. So it never has two windows: the old one closes with its work
//! kept, and that comes back in the new one.

use gpui_kit::{AnyWindowHandle, App, AppContext, Entity};
use wrensmith_project::trust::TrustedProject;

use super::ended::{self, Why};
use super::{Project, close_now};
use crate::projects;
use crate::scenes::open::send_typed;
use crate::tasks;

/// Closes the windows of this folder at the places where it was before. Call it before the folder opens, so that the new
/// window waits for the work of the old one.
pub(crate) fn leave_the_old_place(
    new: &TrustedProject,
    into: Option<&Entity<Project>>,
    cx: &mut App,
) {
    let open = projects::the(cx).read(cx).all_open();
    for (project, window) in open {
        let moved = project
            .read(cx)
            .trusted()
            .is_some_and(|own| own.moved_to(new));
        if moved && into != Some(&project) {
            leave(&project, window, cx);
        }
    }
}

fn leave(project: &Entity<Project>, window: AnyWindowHandle, cx: &mut App) {
    let scenes = project.read(cx).engine().read(cx).scenes().clone();
    drop(send_typed(&scenes, None, cx));
    let left = project.update(cx, |project, cx| project.forbid(None, cx));
    let Some(left) = left else {
        // The person can have asked for the new place in this window, and then it is busy now.
        cx.defer(move |cx| drop(window.update(cx, |_, window, cx| close_now(window, cx))));
        return;
    };
    let focus = cx.focus_handle();
    let (left, is_known) = ended::follow(project, left, focus.clone(), cx);
    let project = project.clone();
    let task = cx.spawn(async move |cx| {
        ended::until_known(is_known, cx).await;
        // Fails when the person closed the window in the meantime.
        drop(cx.update_window(window, |_, window, cx| {
            if left.read(cx).can_be_lost() {
                ended::show(&project, Why::Moved, Some(left), focus, window, cx);
            } else {
                close_now(window, cx);
            }
        }));
    });
    tasks::keep(task, cx);
}
