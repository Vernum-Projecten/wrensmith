// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use super::{Alarm, BACKUP, SHORT, part};
use crate::queue::{Next, Queue};

const LONG: Duration = Duration::from_secs(30);

/// Ends the thread of the alarm also when a test fails.
struct CloseAtTheEnd<'a>(&'a Alarm);

impl Drop for CloseAtTheEnd<'_> {
    fn drop(&mut self) {
        self.0.close();
    }
}

#[test]
fn a_system_that_wakes_too_late_does_not_make_the_next_picture_late() {
    let second = Duration::from_secs(1);
    for later in [0.0, 0.5, 2.0] {
        for limit in [second / 120, second / 60, 30 * second] {
            let (mut passed, mut waits) = (Duration::ZERO, 0);
            while let Some(left) = limit.checked_sub(passed).filter(|left| !left.is_zero()) {
                let wait = part(left);
                passed += wait + wait.mul_f32(later);
                waits += 1;
            }
            assert!(passed <= limit + 2 * SHORT, "{limit:?} took {passed:?}");
            assert!(waits < 40, "{waits} waits in {limit:?}");
        }
    }
}

#[test]
fn it_rings_for_the_next_time_and_not_for_one_that_was_dropped() {
    let alarm = Alarm::new(true);
    let (tell, told) = channel();
    thread::scope(|scope| {
        let _end = CloseAtTheEnd(&alarm);
        scope.spawn(|| alarm.ring(|| tell.send(Instant::now()).expect("the test listens")));
        let start = Instant::now();
        // The alarm waits for this one when a sooner one comes.
        let far = alarm.set(start + 100 * LONG);
        thread::sleep(Duration::from_millis(20));
        let soon = start + Duration::from_millis(100);
        let _soon = alarm.set(soon);
        assert!(told.recv_timeout(LONG).expect("the soon one") >= soon);
        drop(far);
        assert_eq!(alarm.lock().times.len(), 0);
        let quiet = told.recv_timeout(Duration::from_millis(50));
        assert_eq!(quiet, Err(RecvTimeoutError::Timeout));
    });
}

#[test]
fn a_wait_ends_with_the_alarm_and_an_item_ends_it_before() {
    let (alarm, queue) = (Alarm::new(true), Queue::new(1));
    thread::scope(|scope| {
        let _end = CloseAtTheEnd(&alarm);
        scope.spawn(|| alarm.ring(|| queue.wake()));
        let mut earliest = LONG;
        for _ in 0..20 {
            let due = Instant::now() + Duration::from_millis(5);
            assert_eq!(queue.take_until(Some(due), &alarm), Next::Nothing);
            assert!(Instant::now() >= due);
            earliest = earliest.min(due.elapsed());
        }
        // Without the alarm each of them ends later than this.
        assert!(earliest < BACKUP / 2, "{earliest:?}");
        let start = Instant::now();
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(5));
            queue.put(7)
        });
        assert_eq!(queue.take_until(Some(start + LONG), &alarm), Next::Item(7));
        assert!(start.elapsed() < LONG);
        assert_eq!(alarm.lock().times.len(), 0, "nothing is left to ring for");
    });
}

#[test]
fn without_a_thread_nothing_is_set() {
    assert!(Alarm::new(false).set(Instant::now()).is_none());
}
