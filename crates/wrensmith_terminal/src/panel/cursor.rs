// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::{Duration, Instant};

use gpui_kit::{Context, Task, Window};

use super::TerminalPanel;
use crate::running::Command;

/// How long the cursor stays and how long it is away.
const HALF: Duration = Duration::from_millis(530);
/// How long it goes on without a key. After that a terminal at rest needs no time again.
const LASTS: Duration = Duration::from_secs(10);

/// Lets the cursor blink while a person types, when the program asked for that.
#[derive(Debug, Default)]
pub(super) struct Blink {
    is_away: bool,
    since: Option<Instant>,
    task: Option<Task<()>>,
}

impl Blink {
    pub(super) fn is_away(&self) -> bool {
        self.is_away
    }
}

impl TerminalPanel {
    /// Shows the cursor and begins to blink again.
    pub(super) fn blink_again(&mut self, cx: &mut Context<Self>) {
        self.blink.since = Some(Instant::now());
        if self.blink.is_away {
            self.blink.is_away = false;
            cx.notify();
        }
        let blinks = self
            .frame
            .as_ref()
            .and_then(|frame| frame.cursor)
            .is_some_and(|cursor| cursor.blinks);
        if !blinks || cx.reduce_motion() || self.blink.task.is_some() {
            return;
        }
        self.blink.task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(HALF).await;
                let goes_on = this.update(cx, |this, cx| {
                    let is_over = this
                        .blink
                        .since
                        .is_none_or(|since| since.elapsed() >= LASTS);
                    this.blink.is_away = !is_over && !this.blink.is_away;
                    if is_over {
                        this.blink.task = None;
                    }
                    cx.notify();
                    !is_over
                });
                if !goes_on.unwrap_or_default() {
                    return;
                }
            }
        }));
    }

    /// Says whether the person is in this terminal now.
    pub(super) fn is_here(&self, window: &Window) -> bool {
        self.focus.is_focused(window) && window.is_window_active()
    }

    /// Tells the program about the focus, and forgets that it wanted attention.
    pub(super) fn focus_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_focus = self.is_here(window);
        self.send(Command::Focus(has_focus));
        if has_focus {
            self.rang = false;
            self.blink_again(cx);
        } else {
            self.blink.task = None;
            self.blink.is_away = false;
            self.typing.composing = None;
        }
        cx.notify();
    }
}
