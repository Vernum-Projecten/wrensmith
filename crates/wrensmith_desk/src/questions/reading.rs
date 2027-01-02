// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use tracing::error;
use wrensmith_link::message::Refusal;

use crate::ask::Reply;
use crate::bell::Bell;

/// The stack of a thread that reads. The reader of scenes calls itself for each bracket.
const STACK: usize = 16 * 1024 * 1024;

/// A question whose answer needs the disk. It works on another thread, so that a slow disk does not
/// hold up the news of the others.
#[derive(Debug)]
pub(super) struct Reading<Q, A, T> {
    question: Q,
    reply: Reply<A>,
    /// The lock lets other threads hold this.
    result: Mutex<Receiver<Result<T, Refusal>>>,
}

/// How the work stands.
pub(super) enum Read<Q, A, T> {
    Done(Q, Reply<A>, T),
    /// It goes on.
    Open(Reading<Q, A, T>),
    /// The app has its answer.
    Answered,
}

impl<Q, A, T: Send + 'static> Reading<Q, A, T> {
    /// Starts the work. Without a thread the app hears that there is no answer.
    pub(super) fn start(
        question: Q,
        reply: Reply<A>,
        bell: &Bell,
        work: impl FnOnce() -> Result<T, Refusal> + Send + 'static,
    ) -> Option<Self> {
        let (tell, result) = channel();
        let rings = bell.at_the_end();
        let work = move || {
            // What is made later goes first, so the result is there when it rings, also in a panic.
            let _rings = rings;
            let tell = tell;
            // The question can be taken back.
            let _is_wanted = tell.send(work());
        };
        let started = thread::Builder::new()
            .name("disk".to_owned())
            .stack_size(STACK)
            .spawn(work);
        match started {
            Ok(_) => Some(Self {
                question,
                reply,
                result: Mutex::new(result),
            }),
            Err(error) => {
                error!(%error, "the system gives no thread to read");
                reply.refuse(Refusal::NotAnswered);
                None
            }
        }
    }

    pub(super) const fn question(&self) -> &Q {
        &self.question
    }

    pub(super) fn look(self) -> Read<Q, A, T> {
        if self.reply.is_cancelled() {
            // The thread ends by itself, and nobody looks at what it read.
            return Read::Answered;
        }
        self.look_to_the_end()
    }

    /// Looks also when nobody waits for the answer any more, because the work changes what the desk has.
    pub(super) fn look_to_the_end(mut self) -> Read<Q, A, T> {
        let result = match self.result.get_mut() {
            Ok(result) => result.try_recv(),
            Err(_) => Err(TryRecvError::Disconnected),
        };
        match result {
            Ok(Ok(result)) => Read::Done(self.question, self.reply, result),
            Ok(Err(refusal)) => {
                self.reply.refuse(refusal);
                Read::Answered
            }
            Err(TryRecvError::Empty) => Read::Open(self),
            Err(TryRecvError::Disconnected) => {
                error!("the thread that reads a file has a mistake");
                self.reply.refuse(Refusal::NotAnswered);
                Read::Answered
            }
        }
    }
}
