// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use gpui_kit::component::input::{Copy, Paste, SelectAll};
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, App, Context, Div, KeyBinding, KeyBindingContextPredicate, Window, actions,
};

use super::TerminalPanel;
use crate::running::Command;

/// Names the terminal for key bindings.
pub(super) const CONTEXT: &str = "Terminal";

actions!(
    terminal,
    [
        /// Opens the bar that searches the text of the terminal.
        Find,
        /// Goes to the next place that was found, further down.
        FindNext,
        /// Goes to the previous place that was found, further up.
        FindPrevious,
        /// Asks which address on the screen to open.
        OpenLink,
        /// Begins or ends selecting text with the arrow keys.
        SelectWithKeyboard,
        /// Forgets the lines above the part that is shown.
        ForgetLinesAbove,
        /// Starts the program again after it ended.
        StartAgain,
        /// Shows the page above.
        PageUp,
        /// Shows the page below.
        PageDown,
        /// Shows the oldest line.
        Top,
        /// Shows the newest line.
        Bottom,
    ]
);

/// Adds the keys of the terminal.
///
/// Programs on Windows and Linux use Ctrl with every letter, so the app takes Ctrl and Shift there,
/// as other terminals do.
pub(crate) fn bind(cx: &mut App) {
    let everywhere: [(&str, Box<dyn Action>); 6] = [
        ("shift-pageup", Box::new(PageUp)),
        ("shift-pagedown", Box::new(PageDown)),
        ("shift-home", Box::new(Top)),
        ("shift-end", Box::new(Bottom)),
        ("shift-insert", Box::new(Paste)),
        ("ctrl-insert", Box::new(Copy)),
    ];
    let with = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl-shift"
    };
    let also = if cfg!(target_os = "macos") {
        "cmd-shift"
    } else {
        "ctrl-shift"
    };
    let previous = if cfg!(target_os = "macos") {
        "cmd-shift-g"
    } else {
        "ctrl-shift-h"
    };
    let ours: [(String, Box<dyn Action>); 9] = [
        (format!("{with}-c"), Box::new(Copy)),
        (format!("{with}-v"), Box::new(Paste)),
        (format!("{with}-a"), Box::new(SelectAll)),
        (format!("{with}-f"), Box::new(Find)),
        (format!("{with}-g"), Box::new(FindNext)),
        (format!("{with}-k"), Box::new(ForgetLinesAbove)),
        (format!("{also}-u"), Box::new(OpenLink)),
        (format!("{also}-m"), Box::new(SelectWithKeyboard)),
        (previous.to_owned(), Box::new(FindPrevious)),
    ];
    let all = everywhere
        .into_iter()
        .map(|(keys, action)| (keys.to_owned(), action))
        .chain(ours);
    let bindings: Vec<KeyBinding> = all
        .filter_map(|(keys, action)| {
            let context = KeyBindingContextPredicate::parse(CONTEXT).ok()?;
            KeyBinding::load(&keys, action, Some(Rc::new(context)), false, None, cx).ok()
        })
        .collect();
    cx.bind_keys(bindings);
}

impl TerminalPanel {
    /// Lets this part of the window hear the commands.
    pub(super) fn with_commands(element: Div, cx: &mut Context<Self>) -> Div {
        element
            .on_action(cx.listener(|this, _: &Copy, _, _| {
                this.send(Command::Copy { is_marked: false });
            }))
            .on_action(cx.listener(|this, _: &Paste, _, cx| {
                let text = cx.read_from_clipboard().and_then(|item| item.text());
                this.paste(text, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, _| {
                this.send(Command::SelectAll);
            }))
            .on_action(cx.listener(|this, _: &SelectWithKeyboard, _, _| {
                let is_marking = this.frame.as_ref().is_some_and(|frame| frame.is_marking);
                this.send(Command::Mark(!is_marking));
            }))
            .on_action(cx.listener(|this, _: &ForgetLinesAbove, _, _| {
                this.send(Command::Forget);
            }))
            .on_action(cx.listener(|this, _: &OpenLink, window, cx| {
                this.ask_which_link(window, cx);
            }))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(|this, _: &FindNext, _, _| {
                this.send(Command::SearchFurther { up: false });
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, _, _| {
                this.send(Command::SearchFurther { up: true });
            }))
            .on_action(cx.listener(Self::start_again))
            .on_action(cx.listener(|this, _: &PageUp, window, cx| {
                this.scroll(Command::Scroll(this.page()), window, cx);
            }))
            .on_action(cx.listener(|this, _: &PageDown, window, cx| {
                this.scroll(Command::Scroll(this.page().saturating_neg()), window, cx);
            }))
            .on_action(cx.listener(|this, _: &Top, window, cx| {
                this.scroll(Command::ScrollToTop, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Bottom, window, cx| {
                this.scroll(Command::ScrollToBottom, window, cx);
            }))
    }

    /// Sends text of the clipboard, which the program may not get at once.
    pub(super) fn paste(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            self.reader.wrote(&text, cx);
            self.send(Command::Paste {
                text,
                agreed: false,
            });
        }
    }

    /// Moves to older or newer lines. A program that has the whole screen has none above it, so
    /// there it gets the key itself.
    fn scroll(&self, command: Command, _: &Window, cx: &mut Context<Self>) {
        let is_full = self
            .frame
            .as_ref()
            .is_some_and(|frame| frame.modes.fills_the_screen());
        if is_full {
            cx.propagate();
        } else {
            self.send(command);
        }
    }

    /// Returns how many lines a page has, with one line of the page before it.
    fn page(&self) -> i32 {
        let lines = self.cells.as_ref().map_or(1, |cells| cells.lines);
        i32::try_from(lines.saturating_sub(1).max(1)).unwrap_or(1)
    }
}
