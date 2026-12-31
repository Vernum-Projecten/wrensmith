// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use semver::Version;
use serde::Serialize;

use super::{Ended, Gone};
use crate::alarm::Alarm;
use crate::app::MOST_QUESTIONS;
use crate::channel::Stream;
use crate::message::{AnyQuestion, Event, Input, InputNumber, Leaving, Refusal};
use crate::picture::Numbered;
use crate::queue::{Next, Queue};
use crate::wire::{Rubbish, write_body};

/// The most messages that wait for the main loop. After that, the app has to wait.
const MOST_INCOMING: usize = 1024;

/// The most messages that wait for the app, before the engine may add no event.
const MOST_OUTGOING: usize = 256;

/// Both connections after the app welcomed them.
#[derive(Debug)]
pub(super) struct Connection {
    pub(super) messages: Stream,
    pub(super) pictures: Stream,
    pub(super) protocol: u32,
    pub(super) app: Version,
}

/// What waits for the main loop.
#[derive(Debug)]
pub(super) enum Incoming {
    Asked {
        number: u64,
        question: AnyQuestion,
        cancelled: Arc<AtomicBool>,
    },
    Input {
        number: InputNumber,
        input: Input,
    },
    UnknownInput {
        number: InputNumber,
    },
    Ping(u64),
    /// Something else happened that the main loop has to look at.
    Woken,
    Gone(Gone),
}

/// What goes to the app.
pub(super) enum Outgoing {
    Answer {
        number: u64,
        answer: Box<dyn Body>,
    },
    Refusal {
        number: u64,
        refusal: Refusal,
    },
    Event(Event),
    Pong(u64),
    /// Goes nowhere. The writer fills it when everything before it is out, and closes it when that will
    /// never be.
    Mark(Arc<Queue<()>>),
    Goodbye(Leaving),
}

/// An answer of any type.
pub(super) trait Body: Send {
    /// Writes it, and returns whether that worked.
    fn write(&self, to: &mut Vec<u8>) -> bool;
}

impl<T: Serialize + Send> Body for T {
    fn write(&self, to: &mut Vec<u8>) -> bool {
        write_body(to, self).is_ok()
    }
}

/// What is known of the last picture that was shown. Everything is zero before the first.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct LastPicture {
    /// Its number. They have no gaps.
    pub number: u64,
    /// The last input that it shows.
    pub input: InputNumber,
    /// The number of the first picture that showed this input.
    pub first: u64,
}

impl LastPicture {
    /// Notes the next picture.
    pub(super) fn follow(&mut self, input: InputNumber) {
        self.number = self.number.wrapping_add(1);
        if self.first == 0 || self.input != input {
            (self.input, self.first) = (input, self.number);
        }
    }
}

/// What the threads of the connection and the engine share.
pub(crate) struct Shared {
    pub(super) connection: Connection,
    pub(super) inbox: Queue<Incoming>,
    /// Wakes the main loop when its next picture is due.
    pub(super) alarm: Alarm,
    pub(super) outbox: Queue<Outgoing>,
    pub(super) pictures: Queue<Numbered>,
    pub(super) last_picture: Mutex<LastPicture>,
    /// Closed when the last message was written.
    pub(super) written: Queue<()>,
    /// Whether [`Incoming::Woken`] is in the inbox.
    woken: AtomicBool,
    pub(super) over: Over,
    /// Until when the main loop said that it works, and hears nothing meanwhile.
    works_until: Mutex<Option<Instant>>,
    open: Mutex<BTreeMap<u64, Arc<AtomicBool>>>,
}

/// Knows who ended the connection.
#[derive(Default)]
pub(super) struct Over {
    pub(super) how: Mutex<Option<Ended>>,
    pub(super) changed: Condvar,
}

impl Over {
    /// Notes the end. The first one counts.
    pub(super) fn note(&self, by: Ended) {
        let mut how = self.how.lock().unwrap_or_else(PoisonError::into_inner);
        how.get_or_insert(by);
        drop(how);
        self.changed.notify_all();
    }
}

impl Shared {
    pub(super) fn new(connection: Connection) -> Self {
        Self {
            connection,
            inbox: Queue::new(MOST_INCOMING),
            alarm: Alarm::new(Alarm::NEEDED),
            outbox: Queue::new(MOST_OUTGOING),
            pictures: Queue::new(1),
            last_picture: Mutex::default(),
            written: Queue::new(1),
            woken: AtomicBool::new(false),
            over: Over::default(),
            works_until: Mutex::new(None),
            open: Mutex::new(BTreeMap::new()),
        }
    }

    pub(super) fn last_picture(&self) -> MutexGuard<'_, LastPicture> {
        let last = self.last_picture.lock();
        last.unwrap_or_else(PoisonError::into_inner)
    }

    fn open(&self) -> MutexGuard<'_, BTreeMap<u64, Arc<AtomicBool>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets the main loop come round now.
    pub(super) fn wake(&self) {
        if !self.woken.swap(true, Ordering::AcqRel) {
            self.inbox.put_always(Incoming::Woken);
        }
    }

    /// Notes that the main loop came round. From here on it can be woken again.
    pub(super) fn is_awake(&self) {
        self.woken.store(false, Ordering::Release);
    }

    /// Answers a ping for a main loop that said that it works, or hands it on.
    pub(super) fn ping(&self, number: u64) {
        let works = self.works();
        if works.is_some_and(|until| Instant::now() < until) {
            self.outbox.put_always(Outgoing::Pong(number));
        } else {
            self.inbox.put_always(Incoming::Ping(number));
        }
        drop(works);
    }

    /// Notes until when the main loop works, or that it is done.
    pub(super) fn works(&self) -> MutexGuard<'_, Option<Instant>> {
        self.works_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Answers the pings that came before the main loop began to work.
    pub(super) fn answer_pings(&self) {
        self.inbox.change(|waiting| {
            waiting.retain(|incoming| {
                if let Incoming::Ping(number) = incoming {
                    self.outbox.put_always(Outgoing::Pong(*number));
                    return false;
                }
                true
            });
        });
    }

    /// Notes a question, and returns what says whether it was taken back.
    pub(super) fn asked(&self, number: u64) -> Result<Arc<AtomicBool>, Rubbish> {
        let mut open = self.open();
        if open.len() >= MOST_QUESTIONS {
            return Err(Rubbish::TooManyQuestions);
        }
        if open.contains_key(&number) {
            return Err(Rubbish::WrongNumber(number));
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        open.insert(number, Arc::clone(&cancelled));
        Ok(cancelled)
    }

    /// Notes that nobody waits for a question. It can be answered already.
    pub(super) fn cancel(&self, number: u64) {
        if let Some(cancelled) = self.open().get(&number) {
            cancelled.store(true, Ordering::Release);
        }
    }

    /// Sends the answer to a question. There are never more of them than questions.
    pub(super) fn answer(&self, number: u64, answer: Outgoing) {
        self.open().remove(&number);
        self.outbox.put_always(answer);
    }

    /// Waits until everything that was said so far is with the app. Returns whether it is. For an app
    /// that is gone, or goes meanwhile, this ends at once.
    pub(super) fn flush(&self, limit: Duration) -> bool {
        let mark = Arc::new(Queue::new(1));
        self.outbox.put_always(Outgoing::Mark(Arc::clone(&mark)))
            && matches!(mark.take_within(limit), Next::Item(()))
    }

    /// Says goodbye, and waits until that is written.
    pub(super) fn leave(&self, why: Leaving, limit: Duration) {
        self.over.note(Ended::ByTheEngine);
        self.pictures.close();
        self.outbox.put_always(Outgoing::Goodbye(why));
        self.outbox.close();
        let _closed = self.written.take_within(limit);
        self.give_up();
    }

    /// Ends the connection as it is.
    pub(super) fn give_up(&self) {
        self.over.note(Ended::ByTheEngine);
        self.alarm.close();
        self.outbox.close();
        self.pictures.close();
        self.connection.messages.close();
        self.connection.pictures.close();
    }

    /// Tells the main loop that the app is gone.
    pub(super) fn end(&self, how: Gone) {
        self.over.note(Ended::ByTheApp);
        self.inbox.put_always(Incoming::Gone(how));
        self.inbox.close();
        self.outbox.close();
        self.pictures.close();
    }
}
