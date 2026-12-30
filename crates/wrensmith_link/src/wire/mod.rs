// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How a message looks on its way.
//!
//! ```text
//! length  4 bytes, of what follows, the highest byte first
//! kind    1 byte
//! number  8 bytes: of a question, or of an input
//! body    MessagePack, with the names of the fields
//! ```
//!
//! Kind and number stand outside the body, so a body that nobody understands still gets its
//! answer.

mod body;
mod frame;
#[cfg(test)]
mod tests;

pub(crate) use body::{read_body, write_body};
pub(crate) use frame::{Frame, Reader, WriteError, Writer};

use std::io;

/// The most bytes in one message. 5,000 things with their values take about 1.5 MB.
pub const LARGEST_MESSAGE: usize = 16 * 1024 * 1024;

/// The most bytes before both sides know each other.
pub(crate) const LARGEST_GREETING: usize = 16 * 1024;

/// How deep the values in a message can lie in each other.
pub const DEEPEST_MESSAGE: usize = 128;

/// What a message is. The numbers stay the same for ever.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    /// What the engine reads when it starts.
    Invitation,
    /// The first message of a connection.
    Greeting,
    /// What the app says to a greeting.
    Welcome,
    Question,
    /// The result of a question.
    Answer,
    /// A question without a result.
    Refusal,
    Cancel,
    Input,
    Event,
    /// Asks whether the engine still gets to its messages.
    Ping,
    Pong,
    /// The last message. A connection that ends without it broke.
    Goodbye,
}

impl Kind {
    const ALL: [(u8, Self); 12] = [
        (1, Self::Invitation),
        (2, Self::Greeting),
        (3, Self::Welcome),
        (4, Self::Question),
        (5, Self::Answer),
        (6, Self::Refusal),
        (7, Self::Cancel),
        (8, Self::Input),
        (9, Self::Event),
        (10, Self::Ping),
        (11, Self::Pong),
        (12, Self::Goodbye),
    ];

    fn byte(self) -> u8 {
        Self::ALL
            .iter()
            .find_map(|(byte, kind)| (*kind == self).then_some(*byte))
            .unwrap_or_default()
    }

    fn of(byte: u8) -> Option<Self> {
        Self::ALL
            .iter()
            .find_map(|(other, kind)| (*other == byte).then_some(*kind))
    }
}

/// The other side sent something that no version of it sends. The connection ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Rubbish {
    /// A message says that it is longer than any may be.
    #[error("a message of {0} bytes is too long")]
    TooLong(usize),
    /// A message is too short to say what it is.
    #[error("a message of {0} bytes says nothing")]
    TooShort(usize),
    /// Nobody knows this kind of message.
    #[error("no message has the kind {0}")]
    UnknownKind(u8),
    /// This kind of message does not come from that side, or not at this moment.
    #[error("this message does not belong here")]
    WrongKind,
    /// An answer belongs to no question, or a question has a number that is in use.
    #[error("the number {0} belongs to nothing")]
    WrongNumber(u64),
    /// More questions are open than the other side may ask.
    #[error("too many questions are open")]
    TooManyQuestions,
    /// A picture has no valid start.
    #[error("this is no picture")]
    NoPicture,
}

/// Nothing more can be read.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    /// The connection ended, or broke in the middle of a message.
    #[error("the connection is gone")]
    Gone(#[from] io::Error),
    #[error(transparent)]
    Rubbish(#[from] Rubbish),
}
