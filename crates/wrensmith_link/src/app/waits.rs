// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::{MOST_QUESTIONS, Pulse};
use crate::message::Refusal;
use crate::wire::Rubbish;

/// How a question ended.
#[derive(Debug)]
pub(super) enum Outcome<'a> {
    /// The body of the answer.
    Answered(&'a [u8]),
    Refused(Refusal),
    TimedOut,
    DoesNotFit,
    Gone,
}

type Tell = Box<dyn FnOnce(Outcome<'_>) + Send>;

/// The questions without an answer, their time limits, and the pulse of the engine.
pub(super) struct Waits {
    table: Mutex<Table>,
    changed: Condvar,
    pulse: Pulse,
}

struct Table {
    last_number: u64,
    open: BTreeMap<u64, Wait>,
    ping: Option<(u64, Instant)>,
    next_ping: Instant,
    silent: bool,
    closed: bool,
}

/// A question keeps its place until the engine answers, also when nobody waits any more.
struct Wait {
    until: Option<Instant>,
    tell: Option<Tell>,
}

/// Why a question cannot be asked.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum NoRoom {
    TooMany,
    Gone,
}

/// What the clock has to do next.
pub(super) enum Task {
    /// Tell these that their time is over, and the engine that nobody waits.
    TimeOut(Vec<(u64, Tell)>),
    Ping(u64),
    Silent,
    End,
}

impl Waits {
    pub(super) fn new(pulse: Pulse, now: Instant) -> Self {
        let table = Table {
            last_number: 0,
            open: BTreeMap::new(),
            ping: None,
            next_ping: now,
            silent: false,
            closed: false,
        };
        Self {
            table: Mutex::new(table),
            changed: Condvar::new(),
            pulse,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes a question, and returns its number.
    pub(super) fn add(&self, limit: Duration, tell: Tell) -> Result<u64, NoRoom> {
        let mut table = self.lock();
        if table.closed {
            return Err(NoRoom::Gone);
        }
        if table.open.len() >= MOST_QUESTIONS {
            return Err(NoRoom::TooMany);
        }
        let number = table.next_number();
        // A limit that no clock can hold is none.
        let until = Instant::now().checked_add(limit);
        let tell = Some(tell);
        table.open.insert(number, Wait { until, tell });
        drop(table);
        self.changed.notify_all();
        Ok(number)
    }

    /// Ends a question with what the engine said.
    pub(super) fn end(&self, number: u64, outcome: Outcome<'_>) -> Result<(), Rubbish> {
        let wait = self.lock().open.remove(&number);
        let wait = wait.ok_or(Rubbish::WrongNumber(number))?;
        if let Some(tell) = wait.tell {
            tell(outcome);
        }
        Ok(())
    }

    /// Notes that nobody waits for a question any more. Returns whether the engine still
    /// works on it.
    pub(super) fn give_up(&self, number: u64) -> bool {
        let mut table = self.lock();
        let open = table.open.get_mut(&number);
        let tell = open.and_then(|wait| {
            wait.until = None;
            wait.tell.take()
        });
        drop(table);
        tell.is_some()
    }

    /// Notes that the engine got to its messages. Returns whether it was silent before.
    pub(super) fn pong(&self, number: u64) -> Result<bool, Rubbish> {
        let mut table = self.lock();
        if table.ping.is_none_or(|(asked, _)| asked != number) {
            return Err(Rubbish::WrongNumber(number));
        }
        table.ping = None;
        let now = Instant::now();
        table.next_ping = now.checked_add(self.pulse.every).unwrap_or(now);
        let was_silent = std::mem::take(&mut table.silent);
        drop(table);
        self.changed.notify_all();
        Ok(was_silent)
    }

    /// Ends every question. Later ones end at once.
    pub(super) fn close(&self) {
        let mut table = self.lock();
        table.closed = true;
        let open = std::mem::take(&mut table.open);
        drop(table);
        self.changed.notify_all();
        for tell in open.into_values().filter_map(|wait| wait.tell) {
            tell(Outcome::Gone);
        }
    }

    /// Waits until there is something to do.
    pub(super) fn next_task(&self) -> Task {
        let mut table = self.lock();
        loop {
            let now = Instant::now();
            if let Some(task) = table.task(now, self.pulse) {
                return task;
            }
            let pause = table.next_moment(self.pulse).saturating_duration_since(now);
            table = self
                .changed
                .wait_timeout(table, pause)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Table {
    fn next_number(&mut self) -> u64 {
        // At a thousand a second this lasts longer than there are people.
        self.last_number = self.last_number.wrapping_add(1);
        self.last_number
    }

    fn task(&mut self, now: Instant, pulse: Pulse) -> Option<Task> {
        if self.closed {
            return Some(Task::End);
        }
        let late: Vec<_> = self
            .open
            .iter_mut()
            .filter(|(_, wait)| wait.until.is_some_and(|until| until <= now))
            .filter_map(|(number, wait)| {
                wait.until = None;
                Some((*number, wait.tell.take()?))
            })
            .collect();
        if !late.is_empty() {
            return Some(Task::TimeOut(late));
        }
        match self.ping {
            None if self.next_ping <= now => {
                let number = self.next_number();
                self.ping = Some((number, now));
                Some(Task::Ping(number))
            }
            Some((_, asked))
                if !self.silent && now.saturating_duration_since(asked) >= pulse.patience =>
            {
                self.silent = true;
                Some(Task::Silent)
            }
            _ => None,
        }
    }

    /// Returns when to look again, if nothing changes before.
    fn next_moment(&self, pulse: Pulse) -> Instant {
        const LONG: Duration = Duration::from_secs(3600);
        let now = Instant::now();
        let pulse = match self.ping {
            None => Some(self.next_ping),
            Some((_, asked)) if !self.silent => asked.checked_add(pulse.patience),
            Some(_) => None,
        };
        let limits = self.open.values().filter_map(|wait| wait.until);
        limits
            .chain(pulse)
            .min()
            .or_else(|| now.checked_add(LONG))
            .unwrap_or(now)
    }
}
