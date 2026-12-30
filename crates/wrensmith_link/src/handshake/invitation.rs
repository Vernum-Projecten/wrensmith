// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

use super::Token;
use crate::channel::Address;
use crate::wire::{Kind, LARGEST_GREETING, ReadError, Reader, WriteError, Writer, read_body};

/// Where the engine finds the app, and the secret that proves that we started it.
///
/// The app writes it to the standard input of the engine. An argument or a variable of the
/// environment would show it to every program that can list processes.
#[derive(Clone, Deserialize, Serialize)]
pub struct Invitation {
    pub(crate) address: Address,
    pub(crate) token: Token,
}

/// The engine got no invitation.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum InvitationError {
    /// The input ended or cannot be read. The app may have ended first.
    #[error("the invitation of the app cannot be read")]
    Read(#[source] io::Error),
    /// The input holds something else. A person may have started the engine by hand.
    #[error("the engine was not started by Wrensmith")]
    NotOurs,
}

impl Invitation {
    /// Hands the invitation to the engine, through the input of its process.
    ///
    /// # Errors
    ///
    /// Returns an error when the process does not read it, for example because it is gone.
    pub fn give(&self, input: impl Write) -> io::Result<()> {
        let mut writer = Writer::new(input, LARGEST_GREETING);
        match writer.write(Kind::Invitation, 0, self) {
            Ok(()) => writer.into_inner().flush(),
            Err(WriteError::Gone(error)) => Err(error),
            Err(WriteError::DoesNotFit) => Err(io::ErrorKind::InvalidInput.into()),
        }
    }

    /// Reads the invitation in the engine, from its standard input.
    ///
    /// It waits until the app has written it.
    ///
    /// # Errors
    ///
    /// Returns an error when the input ends or holds something else.
    pub fn get(input: impl Read) -> Result<Self, InvitationError> {
        let mut reader = Reader::new(input, LARGEST_GREETING);
        let frame = reader.read().map_err(|error| match error {
            ReadError::Gone(error) => InvitationError::Read(error),
            ReadError::Rubbish(_) => InvitationError::NotOurs,
        })?;
        Some(frame)
            .filter(|frame| frame.kind == Kind::Invitation)
            .and_then(|frame| read_body(frame.body))
            .ok_or(InvitationError::NotOurs)
    }
}

/// Never shows the address or the secret, because this ends up in logs.
impl fmt::Debug for Invitation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Invitation")
    }
}
