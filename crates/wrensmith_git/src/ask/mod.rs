// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions that Git and SSH ask while they work, such as one for a password.
//!
//! Nobody sees a terminal, so a question there would hang for ever. Git and SSH both start a program of
//! our choice instead, with the question as its argument, and read the answer from its output. That
//! program is the app itself. It hands the question to the app that runs, over a private socket or
//! pipe, and writes the answer to Git. The answer goes nowhere else.
//!
//! <https://git-scm.com/docs/gitcredentials#_requesting_credentials> and the environment variables
//! `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE` in <https://man.openbsd.org/ssh.1#ENVIRONMENT>.
//!
//! - `question`: what is asked, and the way to answer
//! - `stand_in`: the app when Git starts it
//! - `door`: the app that runs, where the questions arrive
//! - `wire`: what goes between the two

mod door;
mod question;
mod stand_in;
mod wire;

pub(crate) use door::{Asked, Door};
pub use question::{About, Question, Secret};
pub use stand_in::{Begin, Ready, VARIABLE, answer_for_git};
