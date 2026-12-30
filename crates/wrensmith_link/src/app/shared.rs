// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::last_state::{Ended, LastState};
use super::outbox::{MOST_WAITING, Outgoing, add_input};
use super::waits::Waits;
use super::{Gone, News, Pulse};
use crate::channel::Stream;
use crate::handshake::Introduction;
use crate::message::{Input, InputNumber};
use crate::picture::Picture;
use crate::queue::Queue;

/// The most news that wait for the app.
const MOST_NEWS: usize = 1024;

/// Both connections after they were welcomed.
#[derive(Debug)]
pub(super) struct Connection {
    pub(super) messages: Stream,
    pub(super) pictures: Stream,
    pub(super) protocol: u32,
    pub(super) introduction: Introduction,
}

/// What the threads of the connection and the app share.
pub(super) struct Shared {
    pub(super) connection: Connection,
    pub(super) outbox: Queue<Outgoing>,
    pub(super) news: Queue<News>,
    pub(super) pictures: Queue<Picture>,
    pub(super) waits: Waits,
    last_input: AtomicU64,
    state: Mutex<LastState>,
    /// Has never anything in it, and wakes when scenes are not new any more.
    pub(super) settled: Queue<()>,
    /// Closed when the connection is over.
    pub(super) over: Queue<()>,
    /// Whether somebody said already how it ended.
    ended: Mutex<bool>,
}

impl Shared {
    pub(super) fn new(connection: Connection, pulse: Pulse) -> Self {
        Self {
            connection,
            outbox: Queue::new(MOST_WAITING),
            news: Queue::new(MOST_NEWS),
            pictures: Queue::new(1),
            waits: Waits::new(pulse, Instant::now()),
            last_input: AtomicU64::new(0),
            state: Mutex::new(LastState::default()),
            settled: Queue::new(0),
            over: Queue::new(1),
            ended: Mutex::new(false),
        }
    }

    pub(super) fn state(&self) -> MutexGuard<'_, LastState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn input(&self, input: Input) -> InputNumber {
        if let Input::View { size } = &input {
            self.state().set_view(*size);
        }
        self.send_input(input)
    }

    /// Notes how a question ended in the engine, before the app hears it.
    pub(super) fn answered(&self, number: u64, how: Ended) {
        let mut state = self.state();
        if state.answered(number, how) {
            // The first picture after this shows the scene. The lock keeps the size the newest.
            if let Some(size) = state.view() {
                state.expects(number, self.send_input(Input::View { size }));
            }
            drop(state);
            self.waits.settle_later(number);
        }
    }

    /// Notes a picture that arrived.
    pub(super) fn shown(&self, input: InputNumber) {
        if self.state().shown(input) {
            self.settled.change(|_| {});
        }
    }

    /// Notes that the scenes of these questions are not new any more.
    pub(super) fn settle(&self, questions: &[u64]) {
        self.state().settle(questions);
        self.settled.change(|_| {});
    }

    /// Tells the app when the engine became silent, or answers again.
    pub(super) fn tell_pulse(&self) {
        // Inside the lock of the news, so two threads cannot swap theirs.
        self.news.change(|waiting| {
            let silent = self.waits.news();
            waiting.extend(silent.map(|silent| {
                if silent {
                    News::Silent
                } else {
                    News::Answering
                }
            }));
        });
    }

    fn send_input(&self, input: Input) -> InputNumber {
        let mut number = 0;
        self.outbox.change(|waiting| {
            // Inside the lock, so numbers go out in their order.
            number = self
                .last_input
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_add(1);
            add_input(waiting, number, input);
        });
        InputNumber(number)
    }

    /// Tells the engine that nobody waits for a question, unless it is answered.
    pub(super) fn take_back(&self, number: u64) {
        if self.waits.give_up(number) {
            self.outbox.put_always(Outgoing::Cancel(number));
        }
    }

    /// Says goodbye. The connection is over when the engine is gone too.
    pub(super) fn leave(&self) {
        self.outbox.put_always(Outgoing::Goodbye);
        self.outbox.close();
        self.connection.pictures.say_gone();
        // Nobody takes these any more, and the reader must not wait for that.
        self.news.close();
        self.pictures.close();
    }

    /// Ends everything, and tells the app how. Only the first call counts.
    pub(super) fn end(&self, how: Gone) {
        {
            let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
            if std::mem::replace(&mut *ended, true) {
                return;
            }
        }
        let state = self.state().clone();
        self.outbox.close();
        self.waits.close();
        self.pictures.close();
        self.settled.close();
        self.news.put_always(News::Gone { how, state });
        self.news.close();
        self.connection.pictures.say_gone();
        self.connection.messages.close();
        self.connection.pictures.close();
        self.over.close();
    }
}
