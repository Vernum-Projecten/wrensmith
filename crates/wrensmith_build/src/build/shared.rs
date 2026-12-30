// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::failure::{self, Failure};
use super::messages::{BuildMessage, Program, Said, Weight};
use super::progress::{Line, Phase, Progress};
use super::{BuildEvent, Outcome};

/// The most messages that wait for the app. A broken file can give thousands.
const MOST_MESSAGES: usize = 1_000;

/// The bytes of the words of Cargo that are kept, from the end.
const MOST_WORDS: usize = 64 * 1024;

/// Errors without a place in the code that are kept to find out why a build failed.
const MOST_GENERAL: usize = 20;

/// The most programs of a project that are remembered.
const MOST_PROGRAMS: usize = 100;

/// What a build tells its owner.
///
/// Nothing in here waits for the owner, so a build goes on when nobody listens.
#[derive(Debug, Default)]
pub(super) struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    progress: Progress,
    has_new_progress: bool,
    /// Whether Cargo draws a bar. Then its numbers count, and otherwise the finished parts.
    has_bar: bool,
    messages: VecDeque<BuildMessage>,
    lost: u64,
    words: VecDeque<String>,
    size_of_words: usize,
    general: Vec<String>,
    programs: Vec<Program>,
    outcome: Option<Outcome>,
    /// How many of the two outputs have ended.
    ended_outputs: u8,
    must_stop: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }

    /// Waits until `ready` finds something, or the time is up.
    fn wait_until<T>(
        &self,
        limit: Duration,
        mut ready: impl FnMut(&mut State) -> Option<T>,
    ) -> Option<T> {
        let begun = Instant::now();
        let mut state = self.lock();
        loop {
            if let Some(found) = ready(&mut state) {
                return Some(found);
            }
            let left = limit.saturating_sub(begun.elapsed());
            if left.is_zero() {
                return None;
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    pub(super) fn wait(&self, limit: Duration) -> Option<BuildEvent> {
        self.wait_until(limit, |state| {
            if let Some(message) = state.messages.pop_front() {
                return Some(BuildEvent::Message(message));
            }
            if std::mem::take(&mut state.has_new_progress) {
                return Some(BuildEvent::Progress(state.progress.clone()));
            }
            state.outcome.take().map(BuildEvent::Finished)
        })
    }

    pub(super) fn progress(&self) -> Progress {
        self.lock().progress.clone()
    }

    pub(super) fn details(&self) -> String {
        let state = self.lock();
        state.words.iter().map(String::as_str).collect()
    }

    pub(super) fn lost_messages(&self) -> u64 {
        self.lock().lost
    }

    pub(super) fn ask_to_stop(&self) {
        self.change(|state| state.must_stop = true);
    }

    pub(super) fn must_stop(&self) -> bool {
        self.lock().must_stop
    }

    /// Waits until somebody asks to stop, and says whether that happened within the time.
    pub(super) fn wait_for_stop(&self, limit: Duration) -> bool {
        self.wait_until(limit, |state| state.must_stop.then_some(()))
            .is_some()
    }

    pub(super) fn an_output_ended(&self) {
        self.change(|state| state.ended_outputs = state.ended_outputs.saturating_add(1));
    }

    pub(super) fn wait_for_the_outputs(&self, limit: Duration) {
        let both = self.wait_until(limit, |state| (state.ended_outputs >= 2).then_some(()));
        if both.is_none() {
            tracing::debug!("something that Cargo started still holds its output");
        }
    }

    pub(super) fn finish(&self, outcome: Outcome) {
        self.change(|state| state.outcome = Some(outcome));
    }

    /// Takes a line of the error output.
    pub(super) fn hear(&self, line: &str, said: Line) {
        self.change(|state| {
            let before = state.progress.clone();
            match said {
                Line::Bar { done, total, now } => {
                    state.has_bar = true;
                    state.progress.phase = Phase::Building;
                    state.progress.done = done;
                    state.progress.total = Some(total);
                    state.progress.now = now;
                }
                Line::Phase(phase) => {
                    state.progress.phase = phase;
                    state.keep(line);
                }
                Line::Words => state.keep(line),
            }
            state.has_new_progress |= state.progress != before;
        });
    }

    /// Takes a line of the output.
    pub(super) fn take(&self, said: Said) {
        self.change(|state| match said {
            Said::Message(message) => state.add(message),
            Said::Part { program } => {
                if let Some(program) = program
                    && state.programs.len() < MOST_PROGRAMS
                {
                    state.programs.push(program);
                }
                if !state.has_bar {
                    state.progress.done = state.progress.done.saturating_add(1);
                    state.has_new_progress = true;
                }
            }
        });
    }

    /// Returns the file of the program that `cargo run` would start.
    pub(super) fn program(
        &self,
        manifest: &std::path::Path,
        name: Option<&str>,
    ) -> Option<PathBuf> {
        let state = self.lock();
        let mut own = state.programs.iter().filter(|program| {
            // Cargo leaves out the sign that Windows puts before a resolved path.
            wrensmith_project::readable(&program.manifest) == wrensmith_project::readable(manifest)
                && name.is_none_or(|name| program.name == name)
        });
        match (own.next(), own.next()) {
            (Some(one), None) => Some(one.file.clone()),
            _ => None,
        }
    }

    pub(super) fn failure(&self) -> Failure {
        let words = self.details();
        let state = self.lock();
        failure::find(&words, &state.general, state.progress.errors > 0)
    }
}

impl State {
    fn add(&mut self, message: BuildMessage) {
        let count = match message.weight {
            Weight::Error => &mut self.progress.errors,
            Weight::Warning => &mut self.progress.warnings,
        };
        *count = count.saturating_add(1);
        self.has_new_progress = true;
        if self.general.len() < MOST_GENERAL {
            self.general.extend(failure::general(&message));
        }
        if self.messages.len() < MOST_MESSAGES {
            self.messages.push_back(message);
            return;
        }
        self.lost = self.lost.saturating_add(1);
        // An error is worth more than a warning that nobody has read yet.
        if message.weight == Weight::Error
            && let Some(place) = self
                .messages
                .iter()
                .rposition(|waiting| waiting.weight == Weight::Warning)
        {
            self.messages.remove(place);
            self.messages.push_back(message);
        }
    }

    /// Keeps the words of Cargo, and forgets the oldest when there are too many.
    fn keep(&mut self, line: &str) {
        let mut line: String = line.trim_end().chars().take(4_000).collect();
        line.push('\n');
        self.size_of_words = self.size_of_words.saturating_add(line.len());
        self.words.push_back(line);
        while self.size_of_words > MOST_WORDS {
            let Some(oldest) = self.words.pop_front() else {
                break;
            };
            self.size_of_words = self.size_of_words.saturating_sub(oldest.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::progress;

    fn message(weight: Weight, number: u64) -> Said {
        Said::Message(BuildMessage {
            weight,
            message: number.to_string().into(),
            code: None,
            place: None,
            whole: String::new().into(),
        })
    }

    fn hear(shared: &Shared, line: &str) {
        shared.hear(line, progress::read(line));
    }

    #[test]
    fn a_build_that_nobody_listens_to_stays_within_its_limits() {
        let shared = Shared::default();
        for number in 0..3_000 {
            shared.take(message(Weight::Warning, number));
            hear(&shared, &"word ".repeat(100));
        }
        shared.take(message(Weight::Error, 0));
        assert!(shared.details().len() <= MOST_WORDS);
        assert_eq!(shared.lost_messages(), 2_001);
        assert_eq!(shared.progress().warnings, 3_000);
        let mut errors = 0;
        let mut messages = 0;
        while let Some(BuildEvent::Message(message)) = shared.wait(Duration::ZERO) {
            messages += 1;
            errors += usize::from(message.weight == Weight::Error);
        }
        assert_eq!((messages, errors), (MOST_MESSAGES, 1));
    }

    #[test]
    fn only_the_newest_progress_is_told_and_the_end_comes_last() {
        let shared = Shared::default();
        shared.finish(Outcome::Stopped);
        hear(&shared, "Building [=> ] 1/3: a");
        hear(&shared, "Building [==>] 2/3: b");
        let Some(BuildEvent::Progress(progress)) = shared.wait(Duration::ZERO) else {
            panic!("no progress");
        };
        assert_eq!((progress.done, progress.total), (2, Some(3)));
        assert!(matches!(
            shared.wait(Duration::ZERO),
            Some(BuildEvent::Finished(Outcome::Stopped))
        ));
        assert!(shared.wait(Duration::ZERO).is_none());
    }

    /// A later Cargo can draw another bar, and then the finished parts are what we know.
    #[test]
    fn without_a_bar_the_finished_parts_count() {
        let shared = Shared::default();
        for _ in 0..4 {
            shared.take(Said::Part { program: None });
        }
        let progress = shared.progress();
        assert_eq!((progress.done, progress.total), (4, None));
        hear(&shared, "Building [=> ] 1/9: a");
        shared.take(Said::Part { program: None });
        assert_eq!(shared.progress().done, 1);
    }
}
