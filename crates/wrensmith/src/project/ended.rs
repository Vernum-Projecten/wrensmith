// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question of an open project whose answer about trust does not hold any more, for example
//! because another folder is in its place.
//!
//! Everything has stopped before it comes. It agrees to nothing: looking leads to the normal
//! question about trust, and closing it leaves the window as it is.

use std::cell::Cell;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::{App, Entity, ParentElement, SharedString, Styled, Window};
use wrensmith_project::trust::TrustEnded;

use super::{Project, close, words};
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{button, text};
use crate::projects;
use crate::theme::scaled;

/// What the question says.
struct Says {
    title: Text,
    what: Vec<Text>,
    look: Text,
}

impl Says {
    /// `ran` says that a build or a game can have worked in the folder that is there now.
    fn of(why: TrustEnded, ran: bool) -> Self {
        if why == TrustEnded::AnotherFolder {
            return Self {
                title: Text::new("trust.ended.folder_title"),
                what: vec![
                    Text::new("trust.ended.folder_what"),
                    if ran {
                        Text::new("trust.ended.folder_ran")
                    } else {
                        Text::new("trust.ended.folder_unused")
                    },
                ],
                look: Text::new("trust.ended.look_at_folder"),
            };
        }
        Self {
            title: Text::new("trust.ended.title"),
            what: vec![words::trust_ended(why), Text::new("trust.ended.stopped")],
            look: Text::new("build.ask_about_trust"),
        }
    }
}

/// Says that everything has stopped, and asks what to do.
pub(super) fn ask(
    project: &Entity<Project>,
    why: TrustEnded,
    ran: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let before = window.focused(cx);
    let (focus, is_new) = (cx.focus_handle(), Cell::new(true));
    let project = project.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            focus.focus(window, cx);
        }
        let Says { title, what, look } = Says::of(why, ran);
        let folder = projects::folder_words(project.read(cx).root().folder(), cx);
        let look = button("look-at-folder", look)
            .primary()
            .track_focus(&focus)
            .on_click({
                let project = project.clone();
                move |_, window, cx| {
                    window.close_dialog(cx);
                    project.update(cx, |project, cx| project.ask_again(cx));
                }
            });
        let closes = button("close-project", Text::new("menu.file.close_project")).on_click(
            |_, window, cx| {
                window.close_dialog(cx);
                close(window, cx);
            },
        );
        let what = what.into_iter().enumerate();
        dialog
            .title(SharedString::from(title))
            .width(scaled(560., cx))
            .child(
                v_flex()
                    .gap_3()
                    .children(what.map(|(place, words)| text(("what", place), words)))
                    .child(text("folder", folder).font_family(cx.theme().mono_font_family.clone())),
            )
            .footer(
                DialogFooter::new()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .justify_between()
                    .child(closes)
                    .child(look),
            )
            // It comes by itself, and then a click that was meant for the window lies beside it.
            .overlay_closable(false)
            // The buttons say what they do. Enter elsewhere in the dialog does nothing.
            .on_ok(|_, _, _| false)
            .on_close(give_back(before.clone()))
    });
}
