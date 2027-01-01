// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks at the disk again and again, and tells when something is different.
//!
//! The system can tell about changed files too, and we do not use that: a Mac that builds a game
//! loses most of these messages without a word, and a disk on the network has none.
//!
//! There is one thread for each look. A disk that is away can hold a question for minutes, and
//! then the next ones wait for it, so that no more threads hang on that disk.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gpui_kit::{App, Task};

use super::on_own_thread;

/// How long a person waits at most until a change shows, on a computer that is not very busy.
pub(crate) const EVERY: Duration = Duration::from_secs(2);

/// The pause after a look is so many times longer than the look, so that a slow one costs little
/// too. A busy computer makes a look longer as well, so more than this makes the answer late.
const REST: u32 = 5;

/// The pause is never longer than this, or than the look itself.
const LONGEST_REST: Duration = Duration::from_secs(60);

/// Looks when somebody asks, until it is dropped.
pub(crate) struct Look {
    asks: Sender<()>,
    /// Ends the pause.
    wakes: mpsc::SyncSender<()>,
    _work: Task<()>,
}

impl Look {
    /// Looks now, and tells what it finds each time when that is different.
    ///
    /// `find` gets what the last look found, and a question that says no when nobody waits for its answer any more.
    /// `is_cut_off` says whether a look stopped before its end, because it
    /// took too long.
    pub(crate) fn begin<T: Clone + PartialEq + Send + 'static>(
        name: &str,
        find: impl FnMut(Option<&T>, &dyn Fn() -> bool) -> T + Send + 'static,
        is_cut_off: fn(&T) -> bool,
        cx: &App,
    ) -> (Self, Receiver<T>) {
        let (asks, asked) = async_channel::bounded(1);
        let (tells, found) = async_channel::bounded(1);
        let (wakes, woken) = mpsc::sync_channel(1);
        let work = move || run(find, is_cut_off, &asked, &woken, &tells, pause);
        let look = Self {
            asks,
            wakes,
            _work: on_own_thread(name, work, cx),
        };
        look.again();
        (look, found)
    }

    /// Looks once more, after the pause.
    pub(crate) fn again(&self) {
        match self.asks.try_send(()) {
            // One that waits already stands for this one too.
            Ok(()) | Err(_) => {}
        }
    }

    /// Looks once more without a pause, because a person comes back and expects what is there now.
    pub(crate) fn at_once(&self) {
        self.again();
        match self.wakes.try_send(()) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// Returns how long to wait after a look that took this long, when so many in a row were cut off.
///
/// A computer that was only busy answers soon, so the first pause is short. Each next one is twice as long, until a
/// disk that stays slow has as much rest as after any other look.
fn pause(took: Duration, cut_off: u32) -> Duration {
    let rest = took.saturating_mul(REST).min(LONGEST_REST.max(took));
    match cut_off.checked_sub(1) {
        Some(before) => EVERY.saturating_mul(2_u32.saturating_pow(before)).min(rest),
        None => rest,
    }
}

fn run<T: Clone + PartialEq>(
    mut find: impl FnMut(Option<&T>, &dyn Fn() -> bool) -> T,
    is_cut_off: fn(&T) -> bool,
    asked: &Receiver<()>,
    woken: &mpsc::Receiver<()>,
    tells: &Sender<T>,
    pause: impl Fn(Duration, u32) -> Duration,
) {
    let mut last = None;
    let mut cut_off: u32 = 0;
    while asked.recv_blocking().is_ok() {
        let start = Instant::now();
        let found = find(last.as_ref(), &|| !tells.is_closed());
        let took = start.elapsed();
        cut_off = if is_cut_off(&found) {
            cut_off.saturating_add(1)
        } else {
            0
        };
        if last.as_ref() != Some(&found) {
            last = Some(found.clone());
            if tells.send_blocking(found).is_err() {
                return;
            }
        }
        // It ends early when somebody comes back, and when nobody looks any more.
        match woken.recv_timeout(pause(took, cut_off)) {
            Ok(()) | Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{pause, run};

    #[test]
    fn only_a_difference_is_told_and_each_look_knows_the_last_one() {
        let (asks, asked) = async_channel::bounded(1);
        let (tells, told) = async_channel::bounded(4);
        let (_wakes, woken) = mpsc::sync_channel(1);
        let mut disk = ["a", "a", "b", "a"].into_iter();
        // What stands there now, and how many differences there were.
        let find = move |last: Option<&(&'static str, u32)>, _: &dyn Fn() -> bool| {
            let now = disk.next().unwrap();
            match last {
                Some((before, count)) if *before != now => (now, count + 1),
                Some(last) => *last,
                None => (now, 0),
            }
        };
        thread::scope(|scope| {
            scope.spawn(move || {
                run(
                    find,
                    |_| false,
                    &asked,
                    &woken,
                    &tells,
                    |_, _| Duration::ZERO,
                );
            });
            for _ in 0..4 {
                asks.send_blocking(()).unwrap();
            }
            drop(asks);
        });
        let all: Vec<_> = std::iter::from_fn(|| told.try_recv().ok()).collect();
        assert_eq!(all, [("a", 0), ("b", 1), ("a", 2)]);
    }

    #[test]
    fn a_look_that_was_cut_off_comes_again_soon_and_a_slow_disk_gets_its_rest() {
        const LIMIT: Duration = Duration::from_secs(10);
        let (asks, asked) = async_channel::bounded(1);
        let (tells, told) = async_channel::bounded(8);
        let (_wakes, woken) = mpsc::sync_channel(1);
        let (notes, pauses) = mpsc::channel();
        // Slow for seven looks, then fine, and slow once more.
        let mut disk = [true, true, true, true, true, true, true, false, true].into_iter();
        let looks = disk.len();
        let find = move |_: Option<&bool>, _: &dyn Fn() -> bool| disk.next().unwrap();
        thread::scope(|scope| {
            scope.spawn(move || {
                let note = |_, cut_off| {
                    notes.send(pause(LIMIT, cut_off).as_secs()).unwrap();
                    Duration::ZERO
                };
                run(find, |is_slow| *is_slow, &asked, &woken, &tells, note);
            });
            for _ in 0..looks {
                asks.send_blocking(()).unwrap();
            }
            drop(asks);
        });
        let pauses: Vec<_> = pauses.try_iter().collect();
        assert_eq!(pauses, [2, 4, 8, 16, 32, 50, 50, 50, 2]);
        // What is right again is told at once.
        let all: Vec<_> = std::iter::from_fn(|| told.try_recv().ok()).collect();
        assert_eq!(all, [true, false, true]);
        // A disk that never gets to the end has rest for half of the time.
        let long = Duration::from_secs(120);
        assert_eq!(pause(long, 9), long);
        // One that was cut off early, because there was too much, never waits longer than any other.
        let quick = Duration::from_millis(100);
        assert_eq!(pause(quick, 1), pause(quick, 0));
    }

    /// A look can take minutes, and nobody hears its answer when its window closed.
    #[test]
    fn a_look_ends_when_nobody_waits_for_it() {
        let (asks, asked) = async_channel::bounded(1);
        let (tells, told) = async_channel::bounded(1);
        let (_wakes, woken) = mpsc::sync_channel(1);
        let (begins, begun) = mpsc::channel();
        thread::scope(|scope| {
            let find = move |_: Option<&u32>, goes_on: &dyn Fn() -> bool| {
                begins.send(()).unwrap();
                while goes_on() {
                    thread::sleep(Duration::from_millis(1));
                }
                0
            };
            let pause = |_, _| Duration::ZERO;
            scope.spawn(move || run(find, |_| false, &asked, &woken, &tells, pause));
            asks.send_blocking(()).unwrap();
            begun.recv().unwrap();
            drop(told);
        });
    }

    #[test]
    fn a_person_who_comes_back_does_not_wait_for_the_pause() {
        const PAUSE: Duration = Duration::from_secs(60);
        let (asks, asked) = async_channel::bounded(1);
        let (tells, told) = async_channel::bounded(1);
        let (wakes, woken) = mpsc::sync_channel(1);
        let start = Instant::now();
        thread::scope(|scope| {
            let find = |last: Option<&u32>, _: &dyn Fn() -> bool| last.map_or(0, |last| last + 1);
            scope.spawn(move || run(find, |_| false, &asked, &woken, &tells, |_, _| PAUSE));
            asks.send_blocking(()).unwrap();
            assert_eq!(told.recv_blocking(), Ok(0));
            asks.send_blocking(()).unwrap();
            wakes.send(()).unwrap();
            assert_eq!(told.recv_blocking(), Ok(1));
            // Dropping the look ends the pause too.
            drop((asks, wakes));
        });
        assert!(start.elapsed() < PAUSE);
    }
}
