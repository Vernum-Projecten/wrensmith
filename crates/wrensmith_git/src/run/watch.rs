// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use wrensmith_project::Foreign;

use super::Progress;
use crate::ask::Question;

/// What a command tells while it runs.
#[derive(Debug)]
#[non_exhaustive]
pub enum News {
    /// How far it is. Git tells this for the long steps only.
    Progress(Progress),
    /// Git or SSH waits for an answer. Keep the question until the person gives one.
    Question(Question),
    /// Git takes very long to start. Show that the app waits, with a way to stop. It comes once for a
    /// command, and the next news or the end of the command says that it goes on.
    StartsSlowly,
    /// SSH tells something, such as to touch a security key.
    Notice(Foreign<String>),
}

/// Listens to a command, and can stop it.
///
/// Both functions are called on the thread that asked for the command, many times in a second, so they have
/// to return at once.
#[derive(Clone, Copy)]
pub struct Watch<'a> {
    tell: &'a dyn Fn(News),
    goes_on: &'a dyn Fn() -> bool,
    goes_to_the_end: bool,
}

impl<'a> Watch<'a> {
    /// Listens with `tell`. The command stops soon after `goes_on` says no.
    ///
    /// Whoever drops a question refuses it, so a `tell` that does nothing never hangs.
    #[must_use]
    pub const fn new(tell: &'a dyn Fn(News), goes_on: &'a dyn Fn() -> bool) -> Self {
        Self {
            tell,
            goes_on,
            goes_to_the_end: false,
        }
    }

    pub(crate) fn tell(&self, news: News) {
        (self.tell)(news);
    }

    pub(crate) fn goes_on(&self) -> bool {
        (self.goes_on)()
    }

    pub(crate) const fn goes_to_the_end(&self) -> bool {
        self.goes_to_the_end
    }

    /// Hears the same, and cannot stop. It is for a step that would leave things half done.
    pub(crate) const fn without_stop(self) -> Self {
        Self {
            tell: self.tell,
            goes_on: &|| true,
            goes_to_the_end: true,
        }
    }
}

impl fmt::Debug for Watch<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Watch")
    }
}
