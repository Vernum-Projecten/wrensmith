// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a program wrote, as signs on a screen. Nothing here knows the interface or a process.
//!
//! - `address`: which links may be offered, and where one really goes
//! - `budget`: how much a program can make the app keep
//! - `draw`: makes a picture of the screen for the interface
//! - `frame`: that picture
//! - `guard`: what each sequence of a program may do
//! - `keyboard`: how the program wants to hear about keys
//! - `limit`: cuts a sequence that has no end
//! - `modes`: what the program asked of the terminal
//! - `passed`: how many lines left the screen at its top
//! - `replies`: what the terminal answers
//! - `search`: finds a text in all lines
//! - `selecting`: what the person selects, with the mouse or the keyboard

mod address;
mod budget;
mod draw;
mod frame;
mod guard;
mod keyboard;
mod limit;
mod mend;
mod modes;
mod passed;
mod replies;
mod search;
mod selecting;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Direction, Line};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use wrensmith_process::TerminalSize;

use budget::Budget;
use guard::Guard;
use keyboard::Keyboards;
use limit::Limiter;
use passed::Passed;
use replies::{Listener, Replies};
use search::Search;

pub(crate) use address::Address;
#[cfg(test)]
pub(crate) use frame::Found;
pub(crate) use frame::{Cursor, Frame, Place, Row, Shown, is_rest};
pub(crate) use modes::Modes;
pub(crate) use selecting::{Motion, Unit};

use crate::look::Palette;

/// How often the places that a search found are counted while a program writes.
const COUNT_AGAIN: Duration = Duration::from_millis(250);

/// How often the signs that a program repeats may fill the screen at once.
const SCREENS_AT_ONCE: usize = 64;

/// The smallest screen that `alacritty_terminal` can hold a wide sign on.
const LEAST_COLUMNS: u16 = 2;

/// Is the screen of a program with the lines above it.
pub(crate) struct Screen {
    term: Term<Listener>,
    parser: Processor,
    limiter: Limiter,
    keyboards: Keyboards,
    replies: Rc<Replies>,
    budget: Budget,
    palette: Palette,
    pixels: (u16, u16),
    search: Option<Search>,
    counted: Option<Instant>,
    /// How many bytes came since the screen last changed. They wait while a program says that it is
    /// not done.
    waiting: usize,
    asked_for_pasting: bool,
    passed: Passed,
}

impl Screen {
    pub(crate) fn new(size: TerminalSize, palette: Palette) -> Self {
        let replies = Rc::new(Replies::default());
        let dimensions = Size::from(size);
        Self {
            term: Term::new(
                config(dimensions),
                &dimensions,
                Listener(Rc::clone(&replies)),
            ),
            parser: Processor::new(),
            limiter: Limiter::default(),
            keyboards: Keyboards::default(),
            replies,
            budget: Budget::default(),
            palette,
            pixels: (size.width, size.height),
            search: None,
            counted: None,
            waiting: 0,
            asked_for_pasting: false,
            passed: Passed::default(),
        }
    }

    /// Takes what the program wrote.
    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        self.waiting = self.waiting.saturating_add(bytes.len());
        let signs = self.most_signs();
        let mut guard = Guard {
            term: &mut self.term,
            keyboards: &mut self.keyboards,
            replies: &self.replies,
            budget: &mut self.budget,
            palette: &self.palette,
            pixels: self.pixels,
            signs,
            asked_for_pasting: &mut self.asked_for_pasting,
            passed: &mut self.passed,
        };
        self.limiter
            .feed(bytes, |part| self.parser.advance(&mut guard, part));
        mend::the_keyboard(&mut self.term);
        if self.waits_until().is_none() {
            self.waiting = 0;
        }
    }

    /// Returns how many signs the bytes that wait may write: one each, and the whole screen many
    /// times over with signs that are repeated.
    fn most_signs(&self) -> usize {
        let cells = self.term.columns().saturating_mul(self.term.screen_lines());
        self.waiting
            .saturating_add(cells.saturating_mul(SCREENS_AT_ONCE))
    }

    /// Says whether the program asked to hear what is pasted, since the last time.
    pub(crate) fn takes_pasting(&mut self) -> bool {
        std::mem::take(&mut self.asked_for_pasting)
    }

    /// Returns when the screen has to change, although the program did not say that it is done.
    pub(crate) fn waits_until(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Shows what came after a program asked to wait with it.
    pub(crate) fn wait_no_longer(&mut self) {
        let signs = self.most_signs();
        self.waiting = 0;
        let mut guard = Guard {
            term: &mut self.term,
            keyboards: &mut self.keyboards,
            replies: &self.replies,
            budget: &mut self.budget,
            palette: &self.palette,
            pixels: self.pixels,
            signs,
            asked_for_pasting: &mut self.asked_for_pasting,
            passed: &mut self.passed,
        };
        self.parser.stop_sync(&mut guard);
        mend::the_keyboard(&mut self.term);
    }

    /// Returns what the terminal answers to the program.
    pub(crate) fn take_replies(&self) -> Vec<u8> {
        self.replies.take()
    }

    /// Says whether the bell rang since the last time.
    pub(crate) fn take_bell(&self) -> bool {
        self.replies.take_bell()
    }

    pub(crate) fn modes(&self) -> Modes {
        let term = *self.term.mode();
        let alternate = term.contains(TermMode::ALT_SCREEN);
        Modes {
            term,
            tells_apart: self.keyboards.tells_apart(alternate),
        }
    }

    pub(crate) fn resize(&mut self, size: TerminalSize) {
        self.pixels = (size.width, size.height);
        let dimensions = Size::from(size);
        if (dimensions.columns(), dimensions.screen_lines())
            != (self.term.columns(), self.term.screen_lines())
        {
            // The whole screen scrolls again in another size.
            self.passed.scrolls_whole();
        }
        let is_first = !self.term.mode().contains(TermMode::ALT_SCREEN);
        let above = self.term.grid().history_size();
        self.term.set_options(config(dimensions));
        self.term.resize(dimensions);
        if is_first {
            self.passed.resized(above, self.term.grid().history_size());
        }
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            // These lines are cut at the new width. The others go on in the next line.
            for line in 0..dimensions.screen_lines() {
                mend::wide_signs(&mut self.term, Line::from(line));
            }
        }
    }

    pub(crate) fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
    }

    /// Moves the part that is shown, up with a number above zero.
    pub(crate) fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub(crate) fn scroll_to_the_top(&mut self) {
        self.term.scroll_display(Scroll::Top);
    }

    pub(crate) fn scroll_to_the_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    /// Shows this many lines below the lowest place, for somebody who drags the bar.
    pub(crate) fn scroll_to(&mut self, below: usize) {
        let number = |lines: usize| i32::try_from(lines).unwrap_or(i32::MAX);
        let now = number(self.term.grid().display_offset());
        self.scroll(number(below).saturating_sub(now));
    }

    /// Forgets the lines above the screen.
    pub(crate) fn forget_the_lines_above(&mut self) {
        self.term.selection = None;
        self.term.grid_mut().clear_history();
        mend::the_keyboard(&mut self.term);
    }

    /// Looks for a text, or stops when there is none.
    pub(crate) fn search(&mut self, text: &str) {
        self.search = Search::new(text);
        mend::the_last_line(&mut self.term);
        if let Some(search) = &mut self.search {
            self.term.selection = None;
            search.go(&mut self.term, Direction::Left);
            search.count(&self.term);
        }
        self.counted = Some(Instant::now());
    }

    /// Goes to the next place that was found: up to older lines, or down.
    pub(crate) fn search_further(&mut self, up: bool) {
        mend::the_last_line(&mut self.term);
        if let Some(search) = &mut self.search {
            let direction = if up {
                Direction::Left
            } else {
                Direction::Right
            };
            search.go(&mut self.term, direction);
        }
    }
}

fn config(size: Size) -> Config {
    Config {
        scrolling_history: budget::lines_above(size.columns),
        // The guard answers for the keyboard, and nobody gets the clipboard.
        kitty_keyboard: false,
        osc52: alacritty_terminal::term::Osc52::Disabled,
        ..Config::default()
    }
}

/// Is the size in the way that `alacritty_terminal` asks for it.
#[derive(Clone, Copy)]
struct Size {
    columns: usize,
    lines: usize,
}

impl From<TerminalSize> for Size {
    fn from(size: TerminalSize) -> Self {
        Self {
            columns: size.columns.max(LEAST_COLUMNS).into(),
            lines: size.lines.max(1).into(),
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }

    fn screen_lines(&self) -> usize {
        self.lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}
