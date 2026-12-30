// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::shared::{Outgoing, Shared};
use crate::message::{Question, Refusal};

/// The one answer to a question. Dropping it tells the app that there is none.
#[must_use = "the app waits for the answer"]
pub struct Reply<Q> {
    slip: ReplySlip,
    question: PhantomData<fn() -> Q>,
}

impl<Q: Question> Reply<Q> {
    pub(crate) fn new(slip: ReplySlip) -> Self {
        Self {
            slip,
            question: PhantomData,
        }
    }

    /// Gives the result.
    pub fn give(self, answer: Q::Answer) {
        let number = self.slip.number;
        let answer = Box::new(answer);
        self.slip.send(Outgoing::Answer { number, answer });
    }

    /// Says why there is no result.
    pub fn refuse(self, refusal: Refusal) {
        self.slip.refuse(refusal);
    }

    /// Returns whether the app took the question back. Stop the work then, and refuse with
    /// [`Refusal::Cancelled`].
    ///
    /// For an [`OpenProject`](crate::message::OpenProject), first close the project that was
    /// open. The app takes this answer to mean that it is closed.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.slip.is_cancelled()
    }
}

impl<Q> fmt::Debug for Reply<Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Reply({})", self.slip.number)
    }
}

/// The right to answer one question, without the type of the answer.
pub(crate) struct ReplySlip {
    number: u64,
    cancelled: Arc<AtomicBool>,
    shared: Arc<Shared>,
    used: bool,
}

impl ReplySlip {
    pub(super) fn new(number: u64, cancelled: Arc<AtomicBool>, shared: Arc<Shared>) -> Self {
        Self {
            number,
            cancelled,
            shared,
            used: false,
        }
    }

    pub(super) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub(super) fn refuse(self, refusal: Refusal) {
        let number = self.number;
        self.send(Outgoing::Refusal { number, refusal });
    }

    fn send(mut self, answer: Outgoing) {
        self.used = true;
        self.shared.answer(self.number, answer);
    }
}

impl Drop for ReplySlip {
    fn drop(&mut self) {
        if !self.used {
            let number = self.number;
            let refusal = Refusal::NotAnswered;
            self.shared
                .answer(number, Outgoing::Refusal { number, refusal });
        }
    }
}
