// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::hint::black_box;
use std::io;

use crate::channel::no_random;
use serde::{Deserialize, Serialize};

const BYTES: usize = 32;

/// A secret that proves that a process is the one we started. It counts once.
#[derive(Clone, Deserialize, Serialize)]
#[serde(transparent)]
pub(crate) struct Token([u8; BYTES]);

impl Token {
    pub(crate) fn random() -> io::Result<Self> {
        let mut bytes = [0; BYTES];
        getrandom::fill(&mut bytes).map_err(no_random)?;
        Ok(Self(bytes))
    }

    /// Compares every byte, so the time says nothing about where the first difference is.
    pub(crate) fn is(&self, other: &Self) -> bool {
        let differences = self
            .0
            .iter()
            .zip(&other.0)
            .fold(0, |all, (one, other)| black_box(all | (one ^ other)));
        differences == 0
    }
}

/// Never shows the secret, because this ends up in logs.
impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token")
    }
}
