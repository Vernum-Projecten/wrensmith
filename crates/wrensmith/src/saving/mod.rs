// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saving in the background, in the order of the choices.
//!
//! The interface thread puts a change in an [`Inbox`] and never waits. A job in the background
//! takes everything that is in it. Two jobs never work at the same time, so an old choice
//! cannot overwrite a newer one, and a job that starts later finds the earlier work done.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, PoisonError};

/// Changes that wait to be saved.
///
/// It has no fixed limit, because losing a choice is worse. Each change comes from an action
/// of a person, and the job that comes with it empties the whole inbox.
#[derive(Debug)]
pub(crate) struct Inbox<T> {
    sender: Sender<T>,
    waiting: Mutex<Receiver<T>>,
}

impl<T> Inbox<T> {
    pub(crate) fn new() -> Self {
        let (sender, waiting) = channel();
        Self {
            sender,
            waiting: Mutex::new(waiting),
        }
    }

    /// Adds a change without waiting for the job that is busy.
    pub(crate) fn add(&self, change: T) {
        // NOTE: std::sync::mpsc; sending only fails without a receiver, and this value has it.
        drop(self.sender.send(change));
    }

    /// Hands everything to `work`, after the job before it is done. Call it in the background.
    pub(crate) fn empty<R>(&self, work: impl FnOnce(Vec<T>) -> R) -> R {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        work(waiting.try_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::Duration;

    use super::Inbox;

    #[test]
    fn a_later_job_waits_and_the_newest_change_is_written_last() {
        let inbox = Arc::new(Inbox::new());
        let (written, order) = channel();
        let (started, busy) = channel();
        inbox.add(1);
        let first = {
            let (inbox, written) = (Arc::clone(&inbox), written.clone());
            thread::spawn(move || {
                inbox.empty(|changes| {
                    started.send(()).unwrap();
                    // Long enough for the second job to overtake it, if nothing stopped that.
                    thread::sleep(Duration::from_millis(100));
                    written.send(changes).unwrap();
                });
            })
        };
        busy.recv().unwrap();
        inbox.add(2);
        inbox.add(3);
        inbox.empty(|changes| written.send(changes).unwrap());
        first.join().unwrap();
        assert_eq!(order.try_iter().collect::<Vec<_>>(), [vec![1], vec![2, 3]]);
    }
}
