// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The side of the app: it waits for the engine, asks it things and shows its pictures.
//!
//! Everything on an [`Engine`] comes back at once, so the interface thread may call it. The
//! exceptions are [`Door::wait`] and [`Pending::wait`], which say so.

mod door;
mod last_state;
mod outbox;
mod pending;
mod shared;
#[cfg(test)]
pub(crate) mod tests;
mod threads;
mod waits;

use std::fmt;
use std::future::poll_fn;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use semver::Version;

pub use crate::handshake::{Abilities, Introduction};
use crate::message::{
    Event, Input, InputNumber, Leaving, LoadScene, OpenProject, PathInProject, Question,
};
pub use crate::picture::{Picture, PixelFormat};
use crate::queue::Next;
use crate::wire::Rubbish;
pub use door::{Door, MeetError, Stopper};
pub use last_state::LastState;
pub use pending::{AskError, Pending};
use shared::{Connection, Shared};

/// The most questions that can be open at once.
pub const MOST_QUESTIONS: usize = 64;

/// What the app wants from an engine.
#[derive(Clone, Debug)]
pub struct Expected {
    /// The version of the app, which the engine writes to its log.
    pub app: Version,
    /// The Bevy of the project. The engine fits when the first two numbers are the same.
    pub bevy: Version,
    /// How to notice an engine that hangs.
    pub pulse: Pulse,
}

/// How to notice an engine that hangs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pulse {
    /// The pause between two times of asking whether it is there.
    pub every: Duration,
    /// How long it may take to answer that before the app says so.
    pub patience: Duration,
}

impl Default for Pulse {
    /// Asks every second, and gives the engine 5 seconds.
    fn default() -> Self {
        Self {
            every: Duration::from_secs(1),
            patience: Duration::from_secs(5),
        }
    }
}

/// What the app hears without asking.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum News {
    /// The engine tells something.
    Event(Event),
    /// The engine told something that this version cannot read. It was left out.
    NotUnderstood,
    /// The engine does not get to its messages, so it hangs or works on something long.
    /// Offer to end it.
    Silent,
    /// The engine gets to its messages again.
    Answering,
    /// The connection is over. This is the last news.
    Gone {
        /// How it ended.
        how: Gone,
        /// What was open, for [`Engine::open_again`] with the next engine.
        state: LastState,
    },
}

/// How the connection to the engine ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Gone {
    /// It said goodbye.
    Left(Leaving),
    /// It is gone without a word, so it crashed or something ended it.
    Lost,
    /// It sent something that is no message. End its process.
    Rubbish(Rubbish),
}

/// The engine, as long as this app talks to it. Dropping it says goodbye.
///
/// End its process afterwards when it does not end by itself: an engine that hangs reads no
/// goodbye.
pub struct Engine {
    shared: Arc<Shared>,
}

impl Engine {
    fn start(connection: Connection, pulse: Pulse) -> io::Result<Self> {
        let shared = Arc::new(Shared::new(connection, pulse));
        threads::start(&shared).inspect_err(|_| shared.end(Gone::Lost))?;
        Ok(Self { shared })
    }

    /// Returns what the engine said about itself.
    #[must_use]
    pub fn introduction(&self) -> &Introduction {
        &self.shared.connection.introduction
    }

    /// Returns the version of the protocol that both speak.
    #[must_use]
    pub fn protocol(&self) -> u32 {
        self.shared.connection.protocol
    }

    /// Returns whether the engine can answer this question.
    #[must_use]
    pub fn can<Q: Question>(&self) -> bool {
        self.introduction().abilities.has::<Q>()
    }

    /// Asks the engine something.
    ///
    /// The engine gets questions and inputs in the order of the calls, and may answer in
    /// another one. After `limit` the question is taken back and [`AskError::TimedOut`] is
    /// the answer.
    pub fn ask<Q: Question>(&self, question: Q, limit: Duration) -> Pending<Q::Answer> {
        pending::ask(&self.shared, question, limit)
    }

    /// Tells the engine what the user does in the view, and returns the number of it.
    ///
    /// It always works. When the engine is far behind, it gets [`Input::AllReleased`] and the
    /// newest size in place of what it missed.
    #[expect(clippy::must_use_candidate, reason = "few callers need the number")]
    pub fn input(&self, input: Input) -> InputNumber {
        self.shared.input(input)
    }

    /// Takes the next news, if there is any.
    ///
    /// Take all news often. After 1,024 of them the app stops listening to the engine.
    #[must_use]
    pub fn news(&self) -> Option<News> {
        found(self.shared.news.take())
    }

    /// Waits for the next news. Returns nothing after [`News::Gone`].
    pub async fn next_news(&self) -> Option<News> {
        poll_fn(|context| self.shared.news.poll_take(context)).await
    }

    /// Takes the newest picture that nobody took yet, if there is any.
    #[must_use]
    pub fn picture(&self) -> Option<Picture> {
        found(self.shared.pictures.take())
    }

    /// Waits for a picture that nobody took yet. Returns nothing when the engine is gone.
    pub async fn next_picture(&self) -> Option<Picture> {
        poll_fn(|context| self.shared.pictures.poll_take(context)).await
    }

    /// Returns what is open in the engine.
    #[must_use]
    pub fn state(&self) -> LastState {
        self.shared.state().clone()
    }

    /// Opens again what was open in an engine that is gone.
    ///
    /// The scenes in `leave_closed` stay closed. Put the ones there that
    /// [`LastState::loading`] gives when the engine crashed twice in a row, because they may
    /// be why (Q-19).
    pub fn open_again(
        &self,
        last: &LastState,
        leave_closed: &[PathInProject],
        limit: Duration,
    ) -> OpenedAgain {
        if let Some(size) = last.view() {
            self.input(Input::View { size });
        }
        let project = last.project().cloned();
        let project = project.map(|folder| self.ask(OpenProject { folder }, limit));
        let scenes = last
            .scenes()
            .filter(|scene| !leave_closed.contains(scene))
            .map(|scene| {
                let scene = scene.clone();
                (scene.clone(), self.ask(LoadScene { scene }, limit))
            })
            .collect();
        OpenedAgain { project, scenes }
    }
}

/// The answers to [`Engine::open_again`].
#[derive(Debug)]
#[must_use = "dropping an answer takes the question back"]
pub struct OpenedAgain {
    /// Whether the project opened, when there was one.
    pub project: Option<Pending<crate::message::Done>>,
    /// Whether each scene opened. The last one is in the view.
    pub scenes: Vec<(PathInProject, Pending<crate::message::Done>)>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.leave();
    }
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("introduction", self.introduction())
            .finish_non_exhaustive()
    }
}

fn found<T>(next: Next<T>) -> Option<T> {
    match next {
        Next::Item(item) => Some(item),
        Next::Nothing | Next::Closed => None,
    }
}
