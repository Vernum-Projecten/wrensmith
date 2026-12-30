// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::{MOST_QUESTIONS, Pulse};
use crate::awake::{Awake, LOOK};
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

/// How long after its answer a scene still counts as new when no picture comes.
const SETTLED_AFTER: Duration = Duration::from_secs(2);

/// The questions without an answer, their time limits, and the pulse of the engine.
///
/// Every time in here is one of the clock, which stands still while the computer sleeps.
pub(super) struct Waits {
    table: Mutex<Table>,
    changed: Condvar,
    pulse: Pulse,
}

struct Table {
    clock: Awake,
    last_number: u64,
    open: BTreeMap<u64, Wait>,
    /// The questions whose scenes are new, and until when.
    settling: Vec<(u64, Duration)>,
    ping: Option<(u64, Duration)>,
    next_ping: Duration,
    silent: bool,
    /// What the app heard last about `silent`.
    told_silent: bool,
    closed: bool,
}

/// A question keeps its place until the engine answers, also when nobody waits any more.
struct Wait {
    until: Option<Duration>,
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
    /// The engine became silent, which [`Waits::news`] knows too.
    Silent,
    /// The scenes of these questions are not new any more.
    Settled(Vec<u64>),
    End,
}

impl Waits {
    pub(super) fn new(pulse: Pulse, now: Instant) -> Self {
        let table = Table {
            clock: Awake::start(now),
            last_number: 0,
            open: BTreeMap::new(),
            settling: Vec::new(),
            ping: None,
            next_ping: Duration::ZERO,
            silent: false,
            told_silent: false,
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
    ///
    /// `send` sends it. Its time cannot be over before that, because the engine would hear that
    /// nobody waits for a question that it does not know. It also keeps the numbers in order.
    pub(super) fn add(
        &self,
        limit: Duration,
        tell: Tell,
        send: impl FnOnce(u64),
    ) -> Result<u64, NoRoom> {
        let mut table = self.lock();
        if table.closed {
            return Err(NoRoom::Gone);
        }
        if table.open.len() >= MOST_QUESTIONS {
            return Err(NoRoom::TooMany);
        }
        let number = table.next_number();
        // A limit that no clock can hold is none.
        let until = table.now().checked_add(limit);
        let tell = Some(tell);
        table.open.insert(number, Wait { until, tell });
        send(number);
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

    /// Notes that the engine got to its messages.
    pub(super) fn pong(&self, number: u64) -> Result<(), Rubbish> {
        let mut table = self.lock();
        if table.ping.is_none_or(|(asked, _)| asked != number) {
            return Err(Rubbish::WrongNumber(number));
        }
        table.ping = None;
        table.next_ping = table.now().saturating_add(self.pulse.every);
        table.silent = false;
        drop(table);
        self.changed.notify_all();
        Ok(())
    }

    /// Returns whether the engine is silent, when the app heard something else last.
    ///
    /// Two threads notice silence and its end. Whoever comes first tells how it is now, so the
    /// app never hears the two in the wrong order.
    pub(super) fn news(&self) -> Option<bool> {
        let mut table = self.lock();
        let silent = table.silent;
        (std::mem::replace(&mut table.told_silent, silent) != silent).then_some(silent)
    }

    /// Asks for [`Task::Settled`] some time from now.
    pub(super) fn settle_later(&self, number: u64) {
        let mut table = self.lock();
        let until = table.now().saturating_add(SETTLED_AFTER);
        table.settling.push((number, until));
        drop(table);
        self.changed.notify_all();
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
            let now = table.now();
            if let Some(task) = table.task(now, self.pulse) {
                return task;
            }
            let pause = table.pause(now, self.pulse);
            table = self
                .changed
                .wait_timeout(table, pause)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Table {
    fn now(&mut self) -> Duration {
        self.clock.look(Instant::now())
    }

    fn next_number(&mut self) -> u64 {
        // At a thousand a second this lasts longer than there are people.
        self.last_number = self.last_number.wrapping_add(1);
        self.last_number
    }

    fn task(&mut self, now: Duration, pulse: Pulse) -> Option<Task> {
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
        let settled: Vec<_> = self
            .settling
            .extract_if(.., |(_, until)| *until <= now)
            .map(|(number, _)| number)
            .collect();
        if !settled.is_empty() {
            return Some(Task::Settled(settled));
        }
        match self.ping {
            None if self.next_ping <= now => {
                let number = self.next_number();
                self.ping = Some((number, now));
                Some(Task::Ping(number))
            }
            Some((_, asked)) if !self.silent && now.saturating_sub(asked) >= pulse.patience => {
                self.silent = true;
                Some(Task::Silent)
            }
            _ => None,
        }
    }

    /// Returns how long to wait before looking again, if nothing changes before.
    fn pause(&self, now: Duration, pulse: Pulse) -> Duration {
        let pulse = match self.ping {
            None => Some(self.next_ping),
            Some((_, asked)) if !self.silent => Some(asked.saturating_add(pulse.patience)),
            Some(_) => None,
        };
        let limits = self.open.values().filter_map(|wait| wait.until);
        let settling = self.settling.iter().map(|(_, until)| *until);
        let next = limits.chain(settling).chain(pulse).min();
        next.map_or(LOOK, |next| next.saturating_sub(now).min(LOOK))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::thread;

    use super::{Duration, Instant, NoRoom, Outcome, Pulse, Task, Waits};

    const PULSE: Pulse = Pulse {
        every: Duration::from_secs(1),
        patience: Duration::from_secs(5),
    };

    fn ignore(_: Outcome<'_>) {}

    #[test]
    fn a_night_of_sleep_ends_no_question_and_makes_no_engine_silent() -> Result<(), NoRoom> {
        let mut now = Instant::now();
        let waits = Waits::new(PULSE, now);
        waits.add(Duration::from_secs(10), Box::new(ignore), |_| {})?;
        let mut table = waits.lock();
        let mut later = |by| {
            now += by;
            let time = table.clock.look(now);
            table.task(time, PULSE)
        };
        assert!(matches!(later(Duration::ZERO), Some(Task::Ping(_))));
        let night = Duration::from_hours(8);
        assert!(later(night).is_none(), "nothing ran in the night");
        let second = Duration::from_secs(1);
        let awake: Vec<_> = (0..9).filter_map(|_| later(second)).collect();
        let both =
            matches!(awake.as_slice(), [Task::Silent, Task::TimeOut(late)] if late.len() == 1);
        assert!(both, "both limits count while it is awake");
        Ok(())
    }

    #[test]
    fn a_limit_of_a_minute_ends_after_a_minute() -> Result<(), NoRoom> {
        let quiet = Duration::from_hours(1);
        let pulse = Pulse {
            every: quiet,
            patience: quiet,
        };
        let start = Instant::now();
        let waits = Waits::new(pulse, start);
        let limit = Duration::from_mins(1);
        waits.add(limit, Box::new(ignore), |_| {})?;
        let mut table = waits.lock();
        // Nothing happens, so the clock only looks when its pause is over.
        let mut now = start;
        for _ in 0..1000 {
            let time = table.clock.look(now);
            match table.task(time, pulse) {
                Some(Task::TimeOut(_)) => {
                    let took = now.duration_since(start);
                    assert!(took <= limit + Duration::from_secs(2), "{took:?}");
                    return Ok(());
                }
                Some(_) => {}
                None => now += table.pause(time, pulse),
            }
        }
        panic!("it never ended");
    }

    #[test]
    fn an_engine_that_answers_at_the_last_moment_is_not_silent_afterwards() {
        let pulse = Pulse {
            every: Duration::ZERO,
            patience: Duration::ZERO,
        };
        let waits = Waits::new(pulse, Instant::now());
        for _ in 0..3 {
            let Task::Ping(number) = waits.next_task() else {
                panic!("it asks first");
            };
            assert!(matches!(waits.next_task(), Task::Silent));
            // The answer comes before the clock has told the app of the silence.
            assert_eq!(waits.pong(number), Ok(()));
            assert_eq!((waits.news(), waits.news()), (None, None));
        }
        let Task::Ping(number) = waits.next_task() else {
            panic!("it asks again");
        };
        assert!(matches!(waits.next_task(), Task::Silent));
        assert_eq!((waits.news(), waits.news()), (Some(true), None));
        assert_eq!(waits.pong(number), Ok(()));
        assert_eq!((waits.news(), waits.news()), (Some(false), None));
    }

    #[test]
    fn no_question_is_late_before_it_was_sent() -> Result<(), NoRoom> {
        let quiet = Duration::from_hours(1);
        let pulse = Pulse {
            every: quiet,
            patience: quiet,
        };
        let waits = Waits::new(pulse, Instant::now());
        assert!(matches!(waits.next_task(), Task::Ping(_)));
        thread::scope(|scope| {
            let (tell, told) = channel();
            let waits = &waits;
            waits.add(Duration::ZERO, Box::new(ignore), |_| {
                scope.spawn(move || tell.send(matches!(waits.next_task(), Task::TimeOut(_))));
                let early = told.recv_timeout(Duration::from_millis(50));
                assert_eq!(early, Err(RecvTimeoutError::Timeout));
            })?;
            assert_eq!(told.recv_timeout(Duration::from_secs(30)), Ok(true));
            Ok(())
        })
    }
}
