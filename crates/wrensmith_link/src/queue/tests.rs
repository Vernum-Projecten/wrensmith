// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::task::{Context, Poll, Wake, Waker};
use std::thread;
use std::time::Duration;

use super::{Next, NoPlace, Queue};

/// Much longer than anything here takes, so a slow computer does not fail the tests.
const LONG: Duration = Duration::from_secs(30);

#[test]
fn a_full_queue_takes_nothing_until_there_is_a_place() {
    let queue = Queue::new(2);
    assert_eq!(queue.put(1), Ok(()));
    assert_eq!(queue.put(2), Ok(()));
    assert_eq!(queue.put(3), Err(NoPlace));
    queue.put_always(4);
    assert_eq!(queue.take(), Next::Item(1));
    assert_eq!(queue.put(5), Err(NoPlace));
    assert_eq!(queue.take(), Next::Item(2));
    assert_eq!(queue.put(6), Ok(()));
    let rest: Vec<_> = std::iter::from_fn(|| match queue.take() {
        Next::Item(item) => Some(item),
        Next::Nothing | Next::Closed => None,
    })
    .collect();
    assert_eq!(rest, [4, 6]);
}

#[test]
fn a_closed_queue_still_gives_what_it_has() {
    let queue = Queue::new(2);
    assert_eq!(queue.put(1), Ok(()));
    queue.close();
    assert_eq!(queue.put(2), Err(NoPlace));
    assert!(!queue.put_waiting(2));
    assert_eq!(queue.put_newest(2), Some(2));
    assert_eq!(queue.take_waiting(), Some(1));
    assert_eq!(queue.take_waiting(), None);
    assert_eq!(queue.take_within(LONG), Next::Closed);
}

#[test]
fn only_the_newest_waits_and_the_one_before_comes_back() {
    let queue = Queue::new(1);
    assert_eq!(queue.put_newest(1), None);
    assert_eq!(queue.put_newest(2), Some(1));
    assert_eq!(queue.put_newest(3), Some(2));
    assert_eq!(queue.take(), Next::Item(3));
    assert_eq!(queue.take(), Next::Nothing);
}

#[test]
fn whoever_waits_for_a_place_gets_it() {
    let queue = Queue::new(1);
    assert_eq!(queue.put(0), Ok(()));
    thread::scope(|scope| {
        scope.spawn(|| {
            for item in 1..1000 {
                assert!(queue.put_waiting(item));
            }
            queue.close();
        });
        for item in 0..1000 {
            assert_eq!(queue.take_within(LONG), Next::Item(item));
        }
        assert_eq!(queue.take_waiting(), None);
    });
}

#[test]
fn closing_ends_a_wait_for_a_place() {
    let queue = Queue::new(0);
    let (tell, told) = channel();
    thread::scope(|scope| {
        scope.spawn(|| tell.send(queue.put_waiting(1)));
        queue.close();
        assert_eq!(told.recv_timeout(LONG), Ok(false));
    });
}

#[derive(Default)]
struct Counter(AtomicUsize);

impl Wake for Counter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn every_task_that_waits_is_woken_once() {
    let queue = Queue::new(1);
    let counters = [Arc::new(Counter::default()), Arc::new(Counter::default())];
    let wakers = counters.clone().map(Waker::from);
    for waker in wakers.iter().chain(&wakers) {
        assert_eq!(queue.poll_take(&Context::from_waker(waker)), Poll::Pending);
    }
    assert_eq!(queue.put(7), Ok(()));
    for counter in &counters {
        assert_eq!(counter.0.load(Ordering::Relaxed), 1);
    }
    let context = &Context::from_waker(&wakers[0]);
    assert_eq!(queue.poll_take(context), Poll::Ready(Some(7)));
    assert_eq!(queue.poll_take(context), Poll::Pending);
    queue.close();
    assert_eq!(counters[0].0.load(Ordering::Relaxed), 2);
    assert_eq!(queue.poll_take(context), Poll::Ready(None));
}
