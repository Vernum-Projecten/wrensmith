// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::shared::{Over, Shared};

/// Reaches the connection from other threads, also when the [`Link`](super::Link) is busy.
#[derive(Clone)]
pub struct Handle(Arc<Shared>);

/// Why a connection is over.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Ended {
    /// The app is gone, or it sent something that is no message.
    ByTheApp,
    /// The engine left.
    ByTheEngine,
}

impl Handle {
    pub(super) const fn new(shared: Arc<Shared>) -> Self {
        Self(shared)
    }

    /// Ends the wait of [`next_within`](super::Link::next_within), or the next one when nobody
    /// waits now. Many calls before that count once.
    pub fn wake(&self) {
        self.0.wake();
    }

    /// Says that the main loop works on something long, until what this returns is dropped. The app
    /// then does not take the engine for one that hangs.
    ///
    /// After `limit` it does, so work without an end still shows.
    pub fn works(&self, limit: Duration) -> Working {
        *self.0.works() = Instant::now().checked_add(limit);
        self.0.answer_pings();
        Working(Arc::clone(&self.0))
    }

    /// Waits until the connection is over, and says who ended it.
    ///
    /// It hears that also while the main loop is busy.
    #[must_use]
    pub fn wait_for_the_end(&self) -> Ended {
        self.0.over.wait_for_the_end()
    }
}

/// The main loop works on something long while this is there.
#[must_use]
pub struct Working(Arc<Shared>);

impl Drop for Working {
    fn drop(&mut self) {
        *self.0.works() = None;
    }
}

impl fmt::Debug for Working {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Working").finish_non_exhaustive()
    }
}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Handle").finish_non_exhaustive()
    }
}

impl Over {
    fn wait_for_the_end(&self) -> Ended {
        let (how, ended) = (&self.how, &self.changed);
        let how = how
            .lock()
            .and_then(|how| ended.wait_while(how, |how| how.is_none()));
        // Nothing panics while it holds this lock.
        how.map_or_else(|broken| *broken.into_inner(), |how| *how)
            .unwrap_or(Ended::ByTheApp)
    }
}
