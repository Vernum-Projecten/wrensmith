// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, BufReader, Read, Write};

use serde::Serialize;

use super::{Kind, ReadError, Rubbish, write_body};

/// Kind and number.
const HEAD: usize = 1 + 8;

const LENGTH: usize = 4;

/// A buffer that grew over this for one large message is given back.
const KEEP: usize = 256 * 1024;

/// A message whose body nobody looked at yet.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Frame<'a> {
    pub(crate) kind: Kind,
    pub(crate) number: u64,
    pub(crate) body: &'a [u8],
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum WriteError {
    /// The message is too long or too deep. Nothing was sent, and the next one can be.
    #[error("the message does not fit")]
    DoesNotFit,
    #[error("the connection is gone")]
    Gone(#[from] io::Error),
}

/// Writes messages one after the other, with one buffer for all of them.
pub(crate) struct Writer<W> {
    to: W,
    buffer: Vec<u8>,
    limit: usize,
}

impl<W: Write> Writer<W> {
    pub(crate) fn new(to: W, limit: usize) -> Self {
        Self {
            to,
            buffer: Vec::new(),
            limit,
        }
    }

    pub(crate) fn write(
        &mut self,
        kind: Kind,
        number: u64,
        body: &impl Serialize,
    ) -> Result<(), WriteError> {
        self.write_with(kind, number, |buffer| write_body(buffer, body).is_ok())
    }

    /// Writes a message without a body.
    pub(crate) fn write_empty(&mut self, kind: Kind, number: u64) -> Result<(), WriteError> {
        self.write_with(kind, number, |_| true)
    }

    /// Writes a message whose body comes from a function that says whether it worked.
    pub(crate) fn write_with(
        &mut self,
        kind: Kind,
        number: u64,
        body: impl FnOnce(&mut Vec<u8>) -> bool,
    ) -> Result<(), WriteError> {
        self.buffer.clear();
        self.buffer.extend_from_slice(&[0; LENGTH]);
        self.buffer.push(kind.byte());
        self.buffer.extend_from_slice(&number.to_be_bytes());
        let written = body(&mut self.buffer);
        let length = self.buffer.len().saturating_sub(LENGTH);
        let fits = u32::try_from(length)
            .ok()
            .filter(|_| written && length <= self.limit);
        let sent = match (fits, self.buffer.first_chunk_mut::<LENGTH>()) {
            (Some(length), Some(start)) => {
                *start = length.to_be_bytes();
                self.to.write_all(&self.buffer).map_err(WriteError::Gone)
            }
            _ => Err(WriteError::DoesNotFit),
        };
        if self.buffer.capacity() > KEEP {
            self.buffer = Vec::new();
        }
        sent
    }

    pub(crate) fn into_inner(self) -> W {
        self.to
    }
}

/// Reads messages one after the other, with one buffer for all of them.
pub(crate) struct Reader<R> {
    from: BufReader<R>,
    buffer: Vec<u8>,
    limit: usize,
}

impl<R: Read> Reader<R> {
    pub(crate) fn new(from: R, limit: usize) -> Self {
        Self {
            from: BufReader::new(from),
            buffer: Vec::new(),
            limit,
        }
    }

    /// Reads the next message, and refuses a long one before it takes any memory.
    pub(crate) fn read(&mut self) -> Result<Frame<'_>, ReadError> {
        if self.buffer.capacity() > KEEP {
            self.buffer = Vec::new();
        }
        self.buffer.clear();
        let mut length = [0; LENGTH];
        self.from.read_exact(&mut length)?;
        let length = u32::from_be_bytes(length);
        // A computer where this does not fit has no room for the message either.
        let bytes = usize::try_from(length).unwrap_or(usize::MAX);
        if bytes > self.limit {
            return Err(Rubbish::TooLong(bytes).into());
        }
        // This takes memory as the bytes come, and not for what the length promises.
        let mut rest = self.from.by_ref().take(length.into());
        if rest.read_to_end(&mut self.buffer)? < bytes {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        let Some((head, body)) = self.buffer.split_first_chunk::<HEAD>() else {
            return Err(Rubbish::TooShort(bytes).into());
        };
        let [kind, number @ ..] = *head;
        let kind = Kind::of(kind).ok_or(Rubbish::UnknownKind(kind))?;
        Ok(Frame {
            kind,
            number: u64::from_be_bytes(number),
            body,
        })
    }
}
