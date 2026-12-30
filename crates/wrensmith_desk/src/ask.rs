// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the desk can be asked, and the way of an answer.

use std::fmt;

use async_channel::{Receiver, Sender, bounded};
use wrensmith_link::message::{
    AnswerFileChange, CloseProject, CloseScene, CopyThings, EditScene, ForgetWork, GoToStep,
    ListSteps, ListThings, LoadScene, LookAtScene, OpenProject, Question, ReadThing, Redo, Refusal,
    SaveScene, Undo,
};

/// The answer to a question, as soon as it is there.
///
/// Dropping it before the desk begins takes the question back. The desk works on one question after the
/// other, so a slow disk holds up those behind it.
#[must_use = "dropping it can take the question back"]
pub struct Pending<A>(Receiver<Result<A, DeskError>>);

/// A question has no result.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum DeskError {
    /// The desk gives a reason.
    Refused(Refusal),
    /// The desk is closed.
    Closed,
}

impl fmt::Display for DeskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Closed => f.write_str("the scenes are closed"),
        }
    }
}

impl std::error::Error for DeskError {}

impl<A> Pending<A> {
    /// Waits for the answer in a task.
    ///
    /// # Errors
    ///
    /// Returns an error when the desk gives no result.
    pub async fn answer(self) -> Result<A, DeskError> {
        self.0.recv().await.unwrap_or(Err(DeskError::Closed))
    }

    /// Waits for the answer. Never call it on the interface thread.
    ///
    /// # Errors
    ///
    /// Returns an error when the desk gives no result.
    pub fn wait(self) -> Result<A, DeskError> {
        self.0.recv_blocking().unwrap_or(Err(DeskError::Closed))
    }

    /// Whether the answer is there.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        !self.0.is_empty() || self.0.is_closed()
    }
}

impl<A> fmt::Debug for Pending<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pending").finish_non_exhaustive()
    }
}

/// The one answer to a question.
pub(crate) struct Reply<A>(Sender<Result<A, DeskError>>);

impl<A> Reply<A> {
    pub(crate) fn new() -> (Self, Pending<A>) {
        let (give, take) = bounded(1);
        (Self(give), Pending(take))
    }

    pub(crate) fn give(self, answer: A) {
        self.send(Ok(answer));
    }

    pub(crate) fn refuse(self, refusal: Refusal) {
        self.send(Err(DeskError::Refused(refusal)));
    }

    fn send(self, answer: Result<A, DeskError>) {
        // Nobody may wait any more, and there is room for the only answer.
        let _is_heard = self.0.try_send(answer);
    }

    /// Whether nobody waits any more.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.is_closed()
    }
}

impl<A> fmt::Debug for Reply<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reply").finish_non_exhaustive()
    }
}

mod sealed {
    pub trait Sealed {}
}

/// Something that the desk answers once. The app and an agent ask the same things.
pub trait Ask: Question + sealed::Sealed {
    #[doc(hidden)]
    fn begin(self) -> (Asked, Pending<Self::Answer>);
}

macro_rules! questions {
    ($($question:ident),* $(,)?) => {
        #[doc(hidden)]
        #[derive(Debug)]
        #[allow(clippy::exhaustive_enums, unreachable_pub, private_interfaces, reason = "hidden, only for `Ask`")]
        pub enum Asked {
            $($question($question, Reply<<$question as Question>::Answer>),)*
        }

        $(
            impl sealed::Sealed for $question {}

            impl Ask for $question {
                fn begin(self) -> (Asked, Pending<Self::Answer>) {
                    let (reply, pending) = Reply::new();
                    (Asked::$question(self, reply), pending)
                }
            }
        )*
    };
}

questions! {
    OpenProject, CloseProject, LoadScene, CloseScene, EditScene, Undo, Redo, GoToStep, LookAtScene,
    SaveScene, AnswerFileChange, ListThings, ReadThing, CopyThings, ListSteps, ForgetWork,
}
