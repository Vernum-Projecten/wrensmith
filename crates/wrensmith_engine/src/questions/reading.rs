// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::thread::{self, JoinHandle};

use tracing::error;
use wrensmith_link::Trouble;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{Question, ReasonCode, Refusal};

use crate::scene::Files;

/// The stack of a thread that reads. The reader of scenes calls itself for each bracket.
const STACK: usize = 16 * 1024 * 1024;

/// A question whose answer needs the disk.
pub(super) struct Reading<Q, T> {
    question: Q,
    reply: Reply<Q>,
    work: JoinHandle<Result<T, Refusal>>,
}

impl<Q: Question, T: Send + 'static> Reading<Q, T> {
    /// Starts the work. Without a thread the app hears that there is no answer.
    pub(super) fn start(
        question: Q,
        reply: Reply<Q>,
        files: &Files,
        work: impl FnOnce() -> Result<T, Refusal> + Send + 'static,
    ) -> Option<Self> {
        let files = files.clone();
        let work = move || {
            let result = work();
            files.have_news();
            result
        };
        let started: io::Result<_> = thread::Builder::new()
            .name("disk".to_owned())
            .stack_size(STACK)
            .spawn(work);
        match started {
            Ok(work) => Some(Self {
                question,
                reply,
                work,
            }),
            Err(error) => {
                error!(%error, "the system gives no thread to read");
                reply.refuse(Refusal::NotAnswered);
                None
            }
        }
    }

    /// Returns the result when it worked. The error is this again while the work goes on, and
    /// nothing when the app has its answer.
    pub(super) fn look(self) -> Result<(Q, Reply<Q>, T), Option<Self>> {
        if self.reply.is_cancelled() {
            // The thread ends by itself, and nobody looks at what it read.
            self.reply.refuse(Refusal::Cancelled);
            return Err(None);
        }
        if !self.work.is_finished() {
            return Err(Some(self));
        }
        match self.work.join() {
            Ok(Ok(result)) => Ok((self.question, self.reply, result)),
            Ok(Err(refusal)) => {
                self.reply.refuse(refusal);
                Err(None)
            }
            Err(_) => {
                let problem = "The engine has a mistake and cannot read this file.";
                let trouble = Trouble::new(ReasonCode::EngineBroke, problem);
                self.reply.refuse(trouble.in_scene(None));
                Err(None)
            }
        }
    }
}
