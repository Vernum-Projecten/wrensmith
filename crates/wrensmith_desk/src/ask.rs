// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the desk can be asked, and the way of an answer.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_channel::{Receiver, Sender, bounded};
use wrensmith_link::message::{
    AnswerFileChange, CompareWithFile, ComparedScene, CopiedThings, CopyThings, Done, EditScene,
    ForgetWork, GoToStep, GroupThings, KeepBoth, ListSteps, ListThings, LoadScene, Loaded,
    LookAtScene, MoveThings, PlaceThings, ReadThing, ReadTree, Redo, Refusal, SaveScene,
    SceneEdited, SceneState, Steps, ThingContent, ThingInTree, Things, Undo, UngroupThings,
};

use crate::project::UnsavedScene;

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
    /// These scenes have unsaved edits, so nothing closed. Save them, or hand them back with
    /// [`Unsaved::ThrowAway`](crate::Unsaved::ThrowAway).
    UnsavedEdits(Vec<UnsavedScene>),
    /// The project is closed, and another one may be open.
    OtherProject,
    /// So many questions wait already that this one was not taken. Ask again later.
    TooMany,
    /// The person drags something in this scene, and an agent would end that. Ask again when it is done.
    PersonIsMoving,
    /// The person is asked what happens to unsaved edits, and an agent would change them or the file. Ask again when
    /// that is decided.
    PersonIsAsked,
    /// The desk is closed.
    Closed,
}

impl From<Refusal> for DeskError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl fmt::Display for DeskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::UnsavedEdits(_) => f.write_str("there are unsaved edits"),
            Self::OtherProject => f.write_str("the project is closed"),
            Self::TooMany => f.write_str("too many questions wait"),
            Self::PersonIsMoving => f.write_str(
                "the person is moving something in this scene, so ask again in a moment",
            ),
            Self::PersonIsAsked => {
                f.write_str("the person is asked about unsaved edits, so ask again in a moment")
            }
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
pub(crate) struct Reply<A> {
    to: Sender<Result<A, DeskError>>,
    /// Counts one more when the answer is an error.
    refusals: Option<Arc<AtomicUsize>>,
}

impl<A> Reply<A> {
    pub(crate) fn new() -> (Self, Pending<A>) {
        let (give, take) = bounded(1);
        let reply = Self {
            to: give,
            refusals: None,
        };
        (reply, Pending(take))
    }

    pub(crate) fn counts(self, refusals: &Arc<AtomicUsize>) -> Self {
        Self {
            refusals: Some(Arc::clone(refusals)),
            ..self
        }
    }

    pub(crate) fn give(self, answer: A) {
        self.send(Ok(answer));
    }

    pub(crate) fn refuse(self, error: impl Into<DeskError>) {
        self.send(Err(error.into()));
    }

    pub(crate) fn send(self, answer: Result<A, DeskError>) {
        if answer.is_err()
            && let Some(refusals) = &self.refusals
        {
            refusals.fetch_add(1, Ordering::SeqCst);
        }
        // Nobody may wait any more, and there is room for the only answer.
        let _is_heard = self.to.try_send(answer);
    }

    /// Whether nobody waits any more.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.to.is_closed()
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
pub trait Ask: sealed::Sealed {
    /// What the desk gives when it worked.
    type Answer: Send;

    #[doc(hidden)]
    fn begin(self) -> (Asked, Pending<Self::Answer>);
}

macro_rules! questions {
    ($($question:ident => $answer:ty,)*) => {
        #[doc(hidden)]
        #[derive(Debug)]
        #[allow(clippy::exhaustive_enums, unreachable_pub, private_interfaces, reason = "hidden, only for `Ask`")]
        pub enum Asked {
            $($question($question, Reply<$answer>),)*
        }

        impl Asked {
            pub(crate) fn is_cancelled(&self) -> bool {
                match self {
                    $(Self::$question(_, reply) => reply.is_cancelled(),)*
                }
            }

            pub(crate) fn refuse(self, error: DeskError) {
                match self {
                    $(Self::$question(_, reply) => reply.refuse(error),)*
                }
            }
        }

        $(
            impl sealed::Sealed for $question {}

            impl Ask for $question {
                type Answer = $answer;

                fn begin(self) -> (Asked, Pending<Self::Answer>) {
                    let (reply, pending) = Reply::new();
                    (Asked::$question(self, reply), pending)
                }
            }
        )*
    };
}

questions! {
    LoadScene => Loaded,
    EditScene => SceneEdited,
    MoveThings => SceneEdited,
    PlaceThings => SceneEdited,
    GroupThings => SceneEdited,
    UngroupThings => SceneEdited,
    Undo => SceneEdited,
    Redo => SceneEdited,
    GoToStep => SceneEdited,
    LookAtScene => SceneState,
    SaveScene => SceneState,
    AnswerFileChange => SceneEdited,
    CompareWithFile => ComparedScene,
    KeepBoth => SceneEdited,
    ListThings => Things,
    ReadThing => ThingContent,
    ReadTree => Vec<ThingInTree>,
    CopyThings => CopiedThings,
    ListSteps => Steps,
    ForgetWork => Done,
}
