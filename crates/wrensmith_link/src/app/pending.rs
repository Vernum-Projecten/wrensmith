// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use super::outbox::Outgoing;
use super::shared::Shared;
use super::waits::{NoRoom, Outcome};
use crate::message::{Question, Refusal};
use crate::queue::Queue;
use crate::wire::read_body;

/// The answer to a question, as soon as it is there. It always comes: the question has a
/// time limit, and ends with the connection.
///
/// Wait for it with `.await`, or with [`wait`](Self::wait) on a background thread. Dropping
/// it takes the question back.
#[must_use = "dropping it takes the question back"]
pub struct Pending<A> {
    answer: Arc<Queue<Result<A, AskError>>>,
    /// The question, as long as it can be taken back.
    question: Option<(u64, Arc<Shared>)>,
}

/// A question has no result.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum AskError {
    /// The engine gives a reason.
    #[error(transparent)]
    Refused(#[from] Refusal),
    /// The engine did not answer in time. It was told that nobody waits any more, and may
    /// have done it all the same.
    #[error("the engine did not answer in time")]
    TimedOut,
    /// This engine is too old for the question. [`Engine::can`](super::Engine::can) says so
    /// before.
    #[error("the engine cannot do this")]
    EngineCannot,
    /// 64 questions are open already.
    #[error("too many questions are open")]
    TooMany,
    /// The question is too large for one message.
    #[error("the question is too large")]
    TooLarge,
    /// The answer cannot be read by this version.
    #[error("the answer of the engine cannot be read")]
    NotUnderstood,
    /// The engine is gone.
    #[error("the engine is gone")]
    Gone,
}

pub(super) fn ask<Q: Question>(
    shared: &Arc<Shared>,
    question: Q,
    limit: Duration,
) -> Pending<Q::Answer> {
    let answer = Arc::new(Queue::new(1));
    if !shared.connection.introduction.abilities.has::<Q>() {
        return Pending::over(answer, AskError::EngineCannot);
    }
    let tell = {
        let answer = Arc::clone(&answer);
        move |outcome: Outcome<'_>| {
            let result = match outcome {
                Outcome::Answered(body) => read_body(body).ok_or(AskError::NotUnderstood),
                Outcome::Refused(refusal) => Err(refusal.into()),
                Outcome::TimedOut => Err(AskError::TimedOut),
                Outcome::DoesNotFit => Err(AskError::TooLarge),
                Outcome::Gone => Err(AskError::Gone),
            };
            answer.put_always(result);
            answer.close();
        }
    };
    let question = question.into_any();
    let send = |number| {
        shared.state().asks(number, &question);
        shared
            .outbox
            .put_always(Outgoing::Question { number, question });
    };
    match shared.waits.add(limit, Box::new(tell), send) {
        Ok(number) => Pending {
            answer,
            question: Some((number, Arc::clone(shared))),
        },
        Err(NoRoom::TooMany) => Pending::over(answer, AskError::TooMany),
        Err(NoRoom::Gone) => Pending::over(answer, AskError::Gone),
    }
}

impl<A> Pending<A> {
    fn over(answer: Arc<Queue<Result<A, AskError>>>, error: AskError) -> Self {
        answer.put_always(Err(error));
        answer.close();
        Self {
            answer,
            question: None,
        }
    }

    /// Waits for the answer. Never call it on the interface thread.
    ///
    /// # Errors
    ///
    /// Returns an error when the engine gives no result, or not in time.
    pub fn wait(self) -> Result<A, AskError> {
        // The queue only ends without an answer when somebody took it before.
        self.answer.take_waiting().unwrap_or(Err(AskError::Gone))
    }

    /// Returns the number of the question, when it was sent.
    pub(super) fn number(&self) -> Option<u64> {
        self.question.as_ref().map(|(number, _)| *number)
    }

    /// Lets the engine go on, and forgets the answer.
    pub fn let_go(mut self) {
        self.question = None;
    }
}

impl<A> Future for Pending<A> {
    type Output = Result<A, AskError>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        self.answer
            .poll_take(context)
            .map(|answer| answer.unwrap_or(Err(AskError::Gone)))
    }
}

impl<A> Drop for Pending<A> {
    fn drop(&mut self) {
        if let Some((number, shared)) = self.question.take() {
            shared.take_back(number);
        }
    }
}

impl<A> fmt::Debug for Pending<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pending").finish_non_exhaustive()
    }
}
