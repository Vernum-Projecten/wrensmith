// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::task::Wake;

use crate::desk::Message;

/// Lets the thread of the desk come round, because something is done on another thread.
#[derive(Clone, Debug)]
pub(crate) struct Bell(Sender<Message>);

impl Bell {
    pub(crate) const fn new(to: Sender<Message>) -> Self {
        Self(to)
    }

    pub(crate) fn ring(&self) {
        // Without a desk nobody waits for it.
        let _is_heard = self.0.send(Message::LookRound);
    }
}

/// Rings when it is dropped, so also after a panic.
#[derive(Debug)]
pub(crate) struct AtTheEnd(Bell);

impl Bell {
    pub(crate) fn at_the_end(&self) -> AtTheEnd {
        AtTheEnd(self.clone())
    }
}

impl Drop for AtTheEnd {
    fn drop(&mut self) {
        self.0.ring();
    }
}

/// The engine rings when it has an answer.
impl Wake for Bell {
    fn wake(self: Arc<Self>) {
        self.ring();
    }
}
