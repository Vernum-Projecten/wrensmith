// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::text::Joiner;

/// Holds the last part of what a program wrote.
///
/// A thread reads the output, so the program never has to wait for the app.
pub struct Kept {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Kept {
    // What a program writes never reaches a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kept({} bytes)", self.shared.lock().bytes.len())
    }
}

struct Shared {
    buffer: Mutex<Buffer>,
    changed: Condvar,
}

struct Buffer {
    bytes: VecDeque<u8>,
    limit: usize,
    /// What fell out since the last time that someone took the text.
    lost: u64,
    joiner: Joiner,
    ended: bool,
}

impl Buffer {
    fn add(&mut self, bytes: &[u8]) {
        self.bytes.extend(bytes);
        let too_many = self.bytes.len().saturating_sub(self.limit);
        if too_many > 0 {
            self.bytes.drain(..too_many);
            self.lost = self
                .lost
                .saturating_add(u64::try_from(too_many).unwrap_or(u64::MAX));
        }
    }

    fn take(&mut self) -> KeptText {
        let lost = std::mem::take(&mut self.lost);
        if lost > 0 {
            self.joiner.forget();
            // The rest of a character whose start is lost.
            while self.bytes.front().is_some_and(|byte| byte & 0xC0 == 0x80) {
                self.bytes.pop_front();
            }
        }
        let bytes = Vec::from(std::mem::take(&mut self.bytes));
        let mut text = self.joiner.add(&bytes);
        if self.ended {
            text.push_str(&self.joiner.finish());
        }
        KeptText { text, lost }
    }
}

/// Is a part of the output that nobody took before.
///
/// It is untrusted text and can hold control characters. Never run it and never log it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct KeptText {
    /// What the program wrote. A byte that is no text shows as U+FFFD.
    pub text: String,
    /// How many bytes were thrown away in front of it, because the limit was reached.
    pub lost: u64,
}

impl std::fmt::Debug for KeptText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "KeptText({} bytes, {} lost)", self.text.len(), self.lost)
    }
}

impl Kept {
    /// Starts to read. The thread ends when every writer of the pipe is gone.
    pub(super) fn reading(mut pipe: Box<dyn Read + Send>, limit: usize) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            buffer: Mutex::new(Buffer {
                bytes: VecDeque::new(),
                limit,
                lost: 0,
                joiner: Joiner::default(),
                ended: false,
            }),
            changed: Condvar::new(),
        });
        let writer = Arc::clone(&shared);
        thread::Builder::new()
            .name("program output".into())
            .spawn(move || {
                let mut part = vec![0; 16 * 1024];
                loop {
                    match pipe.read(&mut part) {
                        Ok(0) => break,
                        Ok(size) => {
                            writer.lock().add(part.get(..size).unwrap_or_default());
                            writer.changed.notify_all();
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(error) => {
                            tracing::debug!(%error, "the output of a program stopped");
                            break;
                        }
                    }
                }
                writer.lock().ended = true;
                writer.changed.notify_all();
            })?;
        Ok(Self { shared })
    }

    /// Takes what came in since the last time, without waiting.
    #[must_use]
    pub fn take(&self) -> KeptText {
        self.shared.lock().take()
    }

    /// Waits until something is there to take, the output ends or the time is up.
    ///
    /// Returns `false` when the output has ended and nothing is left.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> bool {
        let buffer = self
            .shared
            .wait_while(limit, |buffer| buffer.bytes.is_empty() && !buffer.ended);
        !(buffer.ended && buffer.bytes.is_empty() && !buffer.joiner.is_waiting())
    }

    /// Waits until the output has ended or the time is up, and says whether it ended.
    ///
    /// It ends when the program and everything that writes to the same output are gone.
    #[must_use]
    pub fn wait_for_the_end(&self, limit: Duration) -> bool {
        self.shared.wait_while(limit, |buffer| !buffer.ended).ended
    }

    /// Waits until `read` finds something in all that is kept, the output ends or the time is up.
    #[cfg(unix)]
    pub(crate) fn wait_for<T>(
        &self,
        limit: Duration,
        read: impl Fn(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let mut found = None;
        drop(self.shared.wait_while(limit, |buffer| {
            found = read(buffer.bytes.make_contiguous());
            found.is_none() && !buffer.ended
        }));
        found
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Buffer> {
        self.buffer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_while(
        &self,
        limit: Duration,
        mut waits: impl FnMut(&mut Buffer) -> bool,
    ) -> MutexGuard<'_, Buffer> {
        let begun = Instant::now();
        let mut buffer = self.lock();
        while waits(&mut buffer) {
            let left = limit.saturating_sub(begun.elapsed());
            if left.is_zero() {
                break;
            }
            buffer = self
                .changed
                .wait_timeout(buffer, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        buffer
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const LONG: Duration = Duration::from_secs(30);

    fn kept(bytes: &[u8], limit: usize) -> Kept {
        Kept::reading(Box::new(io::Cursor::new(bytes.to_vec())), limit).expect("a thread")
    }

    #[test]
    fn the_last_part_stays_and_the_rest_is_counted() {
        let kept = kept(b"0123456789", 4);
        assert!(kept.wait_for_the_end(LONG));
        assert_eq!(
            kept.take(),
            KeptText {
                text: "6789".into(),
                lost: 6
            }
        );
        assert_eq!(kept.take(), KeptText::default());
        assert!(!kept.wait(LONG));
    }

    #[test]
    fn a_character_that_is_cut_by_the_limit_is_left_out() {
        let kept = kept("€€".as_bytes(), 4);
        assert!(kept.wait_for_the_end(LONG));
        assert_eq!(kept.take().text, "€");
    }

    proptest! {
        #[test]
        fn never_more_than_the_limit(size in 0_usize..100_000, limit in 0_usize..5_000) {
            let kept = kept(&vec![b'x'; size], limit);
            prop_assert!(kept.wait_for_the_end(LONG));
            let taken = kept.take();
            prop_assert_eq!(taken.text.len(), size.min(limit));
            prop_assert_eq!(taken.lost, u64::try_from(size.saturating_sub(limit))?);
        }
    }
}
