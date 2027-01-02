// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A game that runs in its own window, as `cargo run` starts it.
//!
//! Cargo itself starts it, because only Cargo knows all that a game needs: `CARGO_MANIFEST_DIR`,
//! where Bevy looks for `assets`, the folders of dynamic libraries, and a runner from the
//! settings. <https://doc.rust-lang.org/cargo/commands/cargo-run.html>

use std::io::{self, Read};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_process::{Folder, Output, Program, Programs, Running, Start, StartError, Word};
use wrensmith_project::Foreign;
use wrensmith_project::look::Game;
use wrensmith_project::trust::TrustedProject;

use crate::build::{Failure, NotStarted, failure, lines, may_start};
use crate::words::Words;

/// How often to look whether the game ended. A request to stop is heard at once.
const LOOK: Duration = Duration::from_millis(100);

/// The time that a game gets to end by itself.
const ENDING: Duration = Duration::from_secs(5);

/// How long to wait for the rest of the output. Something that the game started can hold it.
const REST: Duration = Duration::from_secs(2);

/// So many lines tell why a game crashed.
const LAST: usize = 6;

/// A game that runs. Dropping it ends the game.
#[derive(Debug)]
#[must_use = "dropping it ends the game"]
pub struct RunningGame {
    shared: Arc<Shared>,
}

/// How a game ended.
#[derive(Debug)]
#[non_exhaustive]
pub enum GameEnd {
    /// The player closed it.
    Closed,
    /// Somebody stopped it with [`RunningGame::stop`].
    Stopped,
    /// It ended with an error.
    Crashed {
        /// The last lines that it wrote, from a panic on when there was one.
        last_words: Foreign<String>,
    },
    /// Cargo builds what changed since the last build, and could not. Or it does not know which
    /// program is the game.
    NotBuilt(Failure),
    /// It did not start at all.
    NotStarted(NotStarted),
}

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    words: Words,
    /// What Cargo itself wrote before the game began.
    build: Words,
    has_begun: bool,
    /// How many of the two outputs have ended.
    ended_outputs: u8,
    must_stop: bool,
    end: Option<GameEnd>,
}

impl State {
    /// Takes a line of the errors. The words of Cargo come first there, and the last one of them
    /// names the program that it starts.
    fn hear(&mut self, line: &str) {
        if self.has_begun {
            self.words.keep(line);
        } else if line.trim_start().starts_with("Running `") {
            // NOTE: Cargo 1.101 `src/ops/cargo_run.rs` writes this just before the start.
            self.has_begun = true;
        } else {
            self.build.keep(line);
        }
    }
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
            let waited = self.changed.wait_timeout(state, left);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl RunningGame {
    /// Starts a game of a trusted project. This waits for nothing.
    ///
    /// Build it first, so that the person sees how far that is. Everything that can go wrong
    /// comes as a [`GameEnd`].
    ///
    /// # Errors
    ///
    /// Returns an error when the system gives no thread.
    pub fn start(
        programs: &Arc<Programs>,
        project: &TrustedProject,
        game: &Game,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let (programs, project, game) = (Arc::clone(programs), project.clone(), game.clone());
        let told = Arc::clone(&shared);
        thread::Builder::new().name("game".into()).spawn(move || {
            let end = run(&programs, &project, &game, &told);
            let end = end.unwrap_or_else(GameEnd::NotStarted);
            told.change(|state| state.end = Some(end));
        })?;
        Ok(Self { shared })
    }

    /// Waits for the end, and returns nothing when the time is up. The end comes once.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> Option<GameEnd> {
        self.shared.wait_until(limit, |state| state.end.take())
    }

    /// Returns the last part of what the game wrote, or Cargo while the game did not begin. It never waits.
    ///
    /// Never log it. Show it with [`Foreign::with_its_lines`].
    #[must_use]
    pub fn details(&self) -> Foreign<String> {
        let state = self.shared.lock();
        if state.has_begun {
            state.words.text().into()
        } else {
            state.build.text().into()
        }
    }

    /// Asks the game to end. It never waits, and [`GameEnd::Stopped`] says that it is done.
    pub fn stop(&self) {
        self.shared.change(|state| state.must_stop = true);
    }
}

impl Drop for RunningGame {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(
    programs: &Programs,
    project: &TrustedProject,
    game: &Game,
    shared: &Arc<Shared>,
) -> Result<GameEnd, NotStarted> {
    may_start(project, game)?;
    let start = Start::new(Program::named("cargo"), Folder::project(project))
        .arguments(["run", "--manifest-path"].map(Word::fixed))
        .argument(Word::in_project(&game.manifest))
        .set("CARGO_TERM_COLOR", Word::fixed("never"))
        .set("CARGO_TERM_QUIET", Word::fixed("false"))
        .set("CARGO_TERM_VERBOSE", Word::fixed("false"))
        .set("CARGO_TERM_PROGRESS_WHEN", Word::fixed("never"))
        .set("RUSTUP_AUTO_INSTALL", Word::fixed("0"))
        // `wrensmith_loader` in the game shows a saved scene at once then.
        .set("WRENSMITH_FOLLOW", Word::fixed("1"))
        .output(Output::Direct)
        .errors(Output::Direct);
    let mut running = match programs.start_while(start, &|| !shared.lock().must_stop) {
        Err(StartError::Stopped) => return Ok(GameEnd::Stopped),
        started => started?,
    };
    let output = running.take_output();
    let errors = running.take_errors();
    listen("output of the game", output, shared, |state, line| {
        state.words.keep(line);
    })?;
    listen("errors of the game", errors, shared, State::hear)?;
    let ended = wait(&mut running, shared);
    let both = |state: &mut State| (state.ended_outputs >= 2).then_some(());
    if shared.wait_until(REST, both).is_none() {
        tracing::debug!("something that the game started still holds its output");
    }
    let state = shared.lock();
    Ok(if state.must_stop {
        GameEnd::Stopped
    } else if ended.is_some_and(wrensmith_process::Ended::went_well) {
        GameEnd::Closed
    } else if !state.has_begun {
        let words = state.build.text();
        let has_errors = words.contains("error: could not compile");
        GameEnd::NotBuilt(failure::find(&words, &[], has_errors))
    } else {
        GameEnd::Crashed {
            last_words: last_words(&state.words.text()).into(),
        }
    })
}

fn listen(
    name: &str,
    pipe: Option<impl Read + Send + 'static>,
    shared: &Arc<Shared>,
    take: fn(&mut State, &str),
) -> Result<(), NotStarted> {
    let shared = Arc::clone(shared);
    thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            if let Some(pipe) = pipe {
                lines::each(pipe, |line| shared.change(|state| take(state, line)));
            }
            shared.change(|state| state.ended_outputs = state.ended_outputs.saturating_add(1));
        })
        .map(drop)
        .map_err(NotStarted::System)
}

fn wait(running: &mut Running, shared: &Shared) -> Option<wrensmith_process::Ended> {
    loop {
        if let Some(ended) = running.ended() {
            return Some(ended);
        }
        let must_stop = |state: &mut State| state.must_stop.then_some(());
        if shared.wait_until(LOOK, must_stop).is_some() {
            return match running.end(ENDING) {
                Ok(ended) => Some(ended),
                Err(error) => {
                    tracing::warn!(%error, "a game does not stop");
                    None
                }
            };
        }
    }
}

/// Returns the lines that say why a game ended, from the last panic on when there was one.
fn last_words(words: &str) -> String {
    let lines: Vec<&str> = words
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let panic = lines.iter().rposition(|line| line.contains("panicked at"));
    let start = panic.unwrap_or_else(|| lines.len().saturating_sub(LAST));
    let last = lines.into_iter().skip(start).take(LAST);
    last.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::last_words;

    #[test]
    fn a_panic_counts_more_than_what_follows() {
        let many = "line\n".repeat(20);
        let panic = "thread 'main' panicked at src/main.rs:2:5:\nno map\n";
        let words = format!("{many}{panic}\nnote: run with `RUST_BACKTRACE=1`\n{many}");
        assert!(last_words(&words).starts_with(panic.trim_end()));
        assert_eq!(last_words(&many).lines().count(), super::LAST);
        assert_eq!(last_words(""), "");
    }
}
