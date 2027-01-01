// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question before the line of a game gets another version.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::{Dialog, DialogFooter};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, WindowExt, h_flex, v_flex};
use gpui_kit::{
    App, ClipboardItem, Entity, FocusHandle, ParentElement, SharedString, Styled, Window,
};

use wrensmith_project::loader::TextChange;

use super::super::Project;
use super::Given;
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{self, WithTip, button, copy_button, text};
use crate::theme::scaled;
use crate::window::questions;

/// Shows the line before and after, and writes it when the person agrees.
pub(in crate::project) fn ask(project: &Entity<Project>, window: &mut Window, cx: &mut App) {
    let before = window.focused(cx);
    let (focus, is_new) = (cx.focus_handle(), Cell::new(true));
    let is_copied = Rc::new(Cell::new(false));
    let shown = RefCell::new(None::<TextChange>);
    let of = project.clone();
    let id = window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            focus.focus(window, cx);
        }
        let known = &of.read(cx).library;
        let trouble = known.trouble().map(|words| {
            LiveRegion::new("trouble", words)
                .assertive()
                .text_color(cx.theme().danger)
        });
        let older = known.older().map(|(from, to, change)| Given {
            from: from.clone(),
            to: to.clone(),
            change: change.clone(),
        });
        // While it closes, it still shows what was written.
        let given = older.or_else(|| known.given.clone());
        let dialog = dialog
            .title(SharedString::from(Text::new("library.question.title")))
            .width(scaled(560., cx))
            // The buttons say what they do. Enter elsewhere in the dialog does nothing.
            .on_ok(|_, _, _| false)
            .on_close({
                let (gives_back, project) = (give_back(before.clone()), of.clone());
                move |event, window, cx| {
                    gives_back(event, window, cx);
                    project.update(cx, |project, cx| {
                        project.library.asks = None;
                        cx.notify();
                    });
                }
            });
        let Some(given) = given else {
            return nothing(dialog, &focus, cx).children(trouble);
        };
        let earlier = shown.replace(Some(given.change.clone()));
        if earlier.is_some_and(|earlier| earlier != given.change) {
            is_copied.set(false);
            // The person agrees to what stands there, so they need the time to read it.
            questions::has_changed(window, cx);
        }
        let what = Text::new("library.question.what");
        let what = what.with(&[
            ("from", &given.from.to_string()),
            ("to", &given.to.to_string()),
        ]);
        dialog
            .child(
                v_flex()
                    .gap_3()
                    .child(text("what", what))
                    .child(pieces::change(&given.change, cx))
                    .child(text("build", Text::new("library.question.build")))
                    .children(trouble),
            )
            .footer(
                DialogFooter::new()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .justify_between()
                    .child(copies(&given, &is_copied, cx))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .gap_2()
                            .child(refuses(&of, cx))
                            .child(gives(&of, given, &focus, cx)),
                    ),
            )
    });
    let window = window.window_handle();
    project.update(cx, |project, cx| {
        project.library.trouble = None;
        project.library.asks = Some((window, id));
        cx.notify();
    });
}

/// Somebody else changed the line while the question was there.
fn nothing(dialog: Dialog, focus: &FocusHandle, cx: &App) -> Dialog {
    let closes = button("close-question", Text::new("library.question.close"))
        .primary()
        .track_focus(focus)
        .on_click(|_, window, cx| window.close_dialog(cx));
    dialog
        .child(text("nothing", Text::new("library.question.nothing")))
        .footer(DialogFooter::new().flex_row_dir(cx).child(closes))
}

fn copies(given: &Given, is_copied: &Rc<Cell<bool>>, cx: &App) -> Button {
    let names = (
        Text::new("library.question.copy"),
        Text::new("library.question.copied"),
    );
    let button = copy_button("copy-line", names, is_copied.get(), cx);
    let (is_copied, line) = (Rc::clone(is_copied), given.change.new_lines().join("\n"));
    button.on_click(move |_, window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(line.clone()));
        is_copied.set(true);
        window.refresh();
    })
}

fn refuses(project: &Entity<Project>, cx: &App) -> Button {
    let project = project.clone();
    button("not-now", Text::new("library.not_now"))
        .off_because(waits(&project, cx))
        .on_click(move |_, window, cx| {
            window.close_dialog(cx);
            project.update(cx, Project::refuse_the_library);
        })
}

fn gives(project: &Entity<Project>, given: Given, focus: &FocusHandle, cx: &App) -> Button {
    let project = project.clone();
    button("change-line", Text::new("library.question.change"))
        .primary()
        .off_because(waits(&project, cx))
        .track_focus(focus)
        .on_click(move |_, _, cx| {
            let given = given.clone();
            project.update(cx, |project, cx| project.give_the_library(given, cx));
        })
}

fn waits(project: &Entity<Project>, cx: &App) -> Option<Text> {
    let is_writing = project.read(cx).library.is_writing;
    is_writing.then(|| Text::new("library.question.writing"))
}
