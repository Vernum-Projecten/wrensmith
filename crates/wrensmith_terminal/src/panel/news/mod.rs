// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a screen reader says while a program writes.
//!
//! - `lines`: compares the screen with the one before
//! - `steps`: the text of the screen for Orca, which finds out itself what is new
//! - `typed`: what the person typed, because the screen reader says that already

mod lines;
mod steps;
#[cfg(test)]
mod tests;
mod typed;

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::{Context, Keystroke, SharedString, Styled as _, Task};

use super::TerminalPanel;
use crate::screen::Frame;
use lines::Lines;
use steps::Steps;
use typed::{Did, Typed};

/// How long nothing new has to come before a screen reader hears of it.
const PAUSE: Duration = Duration::from_millis(400);
/// How long it waits at most while a program goes on writing.
const LONGEST: Duration = Duration::from_secs(5);
/// How long typed text is remembered that the program does not show, such as a password.
const HIDDEN: Duration = Duration::from_secs(5);
/// How much text is said at once. Nobody listens to a whole build.
const MOST: usize = 1_500;
/// Orca says itself what is new in a terminal that has the focus. With an announcement it would say all of it twice.
/// It is the only screen reader of Linux, and those of macOS and Windows do not do that.
/// <https://gitlab.gnome.org/GNOME/orca/-/blob/main/src/orca/scripts/terminal/script.py>
const FINDS_NEWS: bool = cfg!(target_os = "linux");

/// Is who listens, such as a screen reader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Hears {
    /// Nothing is compared, and typed text is only wiped.
    #[default]
    Nobody,
    /// The person is in this terminal.
    Here,
    Elsewhere,
}

/// Collects new lines for a screen reader.
#[derive(Debug, Default)]
pub(super) struct Reader {
    /// What the first screen and the other one had the last time that something was said.
    known: [Lines; 2],
    /// The last screen, with what the person typed on it.
    last: Lines,
    is_other: bool,
    typed: Typed,
    /// A command emptied the screen, and what is there now was not said yet.
    is_cleared: bool,
    /// The screen when the person sent the last line.
    asked: Option<Lines>,
    steps: Steps,
    listener: Hears,
    news: SharedString,
    /// The number of the news. The same words again are only said under another one.
    number: usize,
    /// The window has the news.
    was_given: bool,
    since: Option<Instant>,
    speaks: Option<Task<()>>,
}

impl Reader {
    /// Returns what a screen reader says next. It shows nothing.
    pub(super) fn region(&mut self, frame: Option<&Frame>, listener: Hears) -> LiveRegion {
        let begins = self.listener == Hears::Nobody && listener != Hears::Nobody;
        if begins {
            // What is there when somebody begins to listen is no news.
            self.last = frame.map_or_default(Lines::of);
            self.is_other = frame.is_some_and(|frame| frame.modes.fills_the_screen());
            self.known = [self.last.clone(), self.last.clone()];
        }
        self.listener = listener;
        self.was_given = true;
        LiveRegion::new(("terminal-news", self.number), self.news.clone())
            .absolute()
            .size_0()
            .overflow_hidden()
    }

    /// Returns the screen whose text the screen reader gets now, without some of its lines, and whether another one
    /// follows at once.
    pub(super) fn step(&mut self, now: &Arc<Frame>) -> (Arc<Frame>, Range<usize>, bool) {
        if FINDS_NEWS {
            let is_recalled = self.typed.did() == Did::Other;
            self.steps.next(now, is_recalled)
        } else {
            (Arc::clone(now), 0..0, false)
        }
    }

    pub(super) fn forget(&mut self) {
        *self = Self {
            number: self.number,
            listener: self.listener,
            ..Self::default()
        };
    }

    /// Hears typed or pasted text on its way to the program.
    pub(super) fn wrote(&mut self, text: &str, cx: &mut Context<TerminalPanel>) {
        let sent = self.typed.sent();
        let key = self.typed.write(text);
        self.asks(sent);
        // Each text has a time of its own, so that a later key does not keep a password.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIDDEN).await;
            // NOTE: a terminal that was closed has wiped it.
            drop(this.update(cx, |this, _| this.reader.typed.forget_the_hidden(key)));
        })
        .detach();
    }

    /// Hears a key on its way to the program.
    pub(super) fn pressed(&mut self, key: &Keystroke) {
        let sent = self.typed.sent();
        self.typed.press(key);
        self.asks(sent);
    }

    /// Remembers the screen when the person sends a line. `before` is how many they had sent.
    fn asks(&mut self, before: usize) {
        if self.typed.sent() != before && self.listener != Hears::Nobody {
            self.asked = Some(self.last.clone());
        }
    }

    /// The program did not get the text after all.
    pub(super) fn was_not_written(&mut self) {
        self.typed.forget();
    }

    #[cfg(test)]
    fn hidden(&self) -> String {
        self.typed.all_hidden()
    }

    /// Tells that the screen changed. The text is only looked at after a pause.
    pub(super) fn has_news(&mut self, frame: &Frame, cx: &mut Context<TerminalPanel>) {
        if self.listener == Hears::Nobody {
            return;
        }
        // Somebody who only looks at older lines did not make anything new.
        if frame.below == 0 {
            self.look_at(frame);
        }
        let since = *self.since.get_or_insert_with(Instant::now);
        let rest = LONGEST.saturating_sub(since.elapsed()).min(PAUSE);
        // A newer change takes the place of the last one, up to the longest time.
        self.speaks = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(rest).await;
            // NOTE: a terminal that was closed has nothing to say.
            drop(this.update(cx, TerminalPanel::say_the_news));
            cx.background_executor().timer(LONGEST).await;
            // A panel that is shown again would say the last words again.
            drop(this.update(cx, |this, cx| {
                this.reader.news = SharedString::default();
                cx.notify();
            }));
        }));
    }

    fn say(&mut self, lines: &[String]) {
        let mut text = lines.join("\n");
        if !self.was_given && !self.news.is_empty() {
            text = format!("{}\n{text}", self.news);
        }
        // The last words matter most, such as an error after a build.
        let skipped = text.chars().count().saturating_sub(MOST);
        self.news = text.chars().skip(skipped).collect::<String>().into();
        self.number = self.number.wrapping_add(1);
        self.was_given = false;
    }
}

impl Reader {
    /// Finds what the person typed in a new screen. That is only certain with each screen after the last one.
    fn look_at(&mut self, frame: &Frame) {
        let mut lines = Lines::of(frame);
        let is_other = frame.modes.fills_the_screen();
        if is_other == self.is_other {
            lines.find_typed(&self.last, &mut self.typed);
            let asked = self.asked.as_ref();
            if let Some(is_cleared) = asked.and_then(|asked| lines.was_cleared_since(asked)) {
                self.asked = None;
                self.is_cleared |= is_cleared;
                if is_cleared {
                    self.steps.begin_empty();
                }
            }
        } else if is_other {
            // A program that takes the other screen again begins with an empty one.
            self.known = [std::mem::take(&mut self.known[0]), Lines::default()];
        } else {
            lines.find_typed(&self.known[0], &mut self.typed);
        }
        self.is_other = is_other;
        self.last = lines;
    }

    /// Returns what came since the last time.
    fn news(&mut self) -> Vec<String> {
        let [first, other] = &mut self.known;
        let known = if self.is_other { other } else { first };
        let is_cleared = std::mem::take(&mut self.is_cleared);
        let news = self.last.since(known, is_cleared, self.typed.did());
        known.clone_from(&self.last);
        if !news.is_empty() {
            self.typed.was_answered();
        }
        news
    }
}

impl TerminalPanel {
    fn say_the_news(&mut self, cx: &mut Context<Self>) {
        self.reader.since = None;
        let news = self.reader.news();
        let is_said = FINDS_NEWS && self.reader.listener == Hears::Here;
        if !news.is_empty() && !is_said {
            self.reader.say(&news);
            cx.notify();
        }
    }
}
