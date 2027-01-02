// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use super::shared::{Outgoing, Shared};
use crate::message::{AnyQuestion, Question, Refusal};

/// The longest time that the answer about a project waits for the app. It takes that long only when the
/// app does not read, and then the engine goes on.
const HEARD: Duration = Duration::from_secs(1);

/// The one answer to a question. Dropping it tells the app that there is none, except in a panic.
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
    ///
    /// For an [`OpenProject`](crate::message::OpenProject) this waits until the app has it. An engine
    /// that crashes at the first scene would take it along, and the app would blame no scene.
    pub fn give(self, answer: Q::Answer) {
        let number = self.slip.number;
        let answer = Box::new(answer);
        self.slip.send(Outgoing::Answer { number, answer });
    }

    /// Says why there is no result.
    ///
    /// For an [`OpenProject`](crate::message::OpenProject) this waits too. Without the reason the app
    /// would start one engine after the other for a folder that none can open.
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
    opens_project: bool,
    used: bool,
}

impl ReplySlip {
    pub(super) fn new(
        number: u64,
        question: &AnyQuestion,
        cancelled: Arc<AtomicBool>,
        shared: Arc<Shared>,
    ) -> Self {
        Self {
            number,
            cancelled,
            shared,
            opens_project: matches!(question, AnyQuestion::OpenProject(_)),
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
        if self.opens_project {
            let _is_heard = self.shared.flush(HEARD);
        }
    }
}

impl Drop for ReplySlip {
    fn drop(&mut self) {
        // A panic ends the engine, and the app finds the scene to blame among the questions without an answer.
        if !self.used && !thread::panicking() {
            let number = self.number;
            let refusal = Refusal::NotAnswered;
            self.shared
                .answer(number, Outgoing::Refusal { number, refusal });
        }
    }
}
