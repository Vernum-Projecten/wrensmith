// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::sync::Arc;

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

    /// Waits until the connection is over, and says who ended it.
    ///
    /// It hears that also while the main loop is busy. When more than a thousand messages wait
    /// for the main loop, it hears it only after the loop took some.
    #[must_use]
    pub fn wait_for_the_end(&self) -> Ended {
        self.0.over.wait_for_the_end()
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
