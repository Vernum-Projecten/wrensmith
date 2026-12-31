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

/// Collects new lines for a screen reader.
#[derive(Debug, Default)]
pub(super) struct Reader {
    /// What the first screen and the other one had the last time.
    known: [Lines; 2],
    typed: Typed,
    steps: Steps,
    /// The person is in this terminal.
    is_here: bool,
    news: SharedString,
    /// The number of the news. The same words again are only said under another one.
    number: usize,
    /// The window has the news.
    was_given: bool,
    since: Option<Instant>,
    speaks: Option<Task<()>>,
    forgets: Option<Task<()>>,
}

impl Reader {
    /// Returns what a screen reader says next. It shows nothing.
    pub(super) fn region(&mut self, is_here: bool) -> LiveRegion {
        self.is_here = is_here;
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
            self.steps.next(now, self.typed.did() == Did::Other)
        } else {
            (Arc::clone(now), 0..0, false)
        }
    }

    pub(super) fn forget(&mut self) {
        let number = self.number;
        *self = Self::default();
        self.number = number;
    }

    /// Hears typed or pasted text on its way to the program.
    pub(super) fn wrote(&mut self, text: &str, cx: &mut Context<TerminalPanel>) {
        self.typed.write(text);
        self.forget_later(cx);
    }

    /// Hears a key on its way to the program.
    pub(super) fn pressed(&mut self, key: &Keystroke, cx: &mut Context<TerminalPanel>) {
        self.typed.press(key);
        self.forget_later(cx);
    }

    /// The program did not get the text after all.
    pub(super) fn was_not_written(&mut self) {
        self.typed.forget();
    }

    #[cfg(test)]
    fn remembers_typed_text(&self) -> bool {
        !self.typed.is_empty()
    }

    fn forget_later(&mut self, cx: &mut Context<TerminalPanel>) {
        self.forgets = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIDDEN).await;
            // NOTE: a terminal that was closed has wiped it.
            drop(this.update(cx, |this, _| this.reader.typed.forget_the_hidden()));
        }));
    }

    /// Tells that the screen changed. The text is only looked at after a pause.
    pub(super) fn has_news(&mut self, cx: &mut Context<TerminalPanel>) {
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
        self.typed.was_answered();
    }
}

impl TerminalPanel {
    fn say_the_news(&mut self, cx: &mut Context<Self>) {
        self.reader.since = None;
        let Some(frame) = &self.frame else {
            return;
        };
        // Somebody who only looks at older lines did not make anything new.
        if frame.below > 0 {
            return;
        }
        let mut lines = Lines::of(frame);
        let [first, other] = &mut self.reader.known;
        let known = if frame.modes.fills_the_screen() {
            other
        } else {
            // A program that takes the other screen again begins with an empty one.
            *other = Lines::default();
            first
        };
        let news = lines.since(known, &mut self.reader.typed);
        *known = lines;
        let is_said = FINDS_NEWS && self.reader.is_here;
        if !news.is_empty() && !is_said {
            self.reader.say(&news);
            cx.notify();
        }
    }
}
