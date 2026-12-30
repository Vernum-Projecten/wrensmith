// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, BufRead as _, BufReader, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// More than any question or answer needs. A server can put a long text into a question.
const LONGEST: u64 = 64 * 1024;

/// What the stand-in says to the app.
#[derive(Deserialize, Serialize)]
pub(super) struct Asks {
    pub(super) words: String,
    /// What `SSH_ASKPASS_PROMPT` says, if it is set.
    pub(super) hint: Option<String>,
}

/// What the app says to the stand-in. Without an answer, the person refused.
#[derive(Deserialize, Serialize)]
pub(super) struct Answers {
    pub(super) answer: Option<String>,
}

/// Writes one message as a line. JSON has no new line inside a text.
pub(super) fn say(mut to: impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    to.write_all(&line)?;
    to.flush()
}

/// Reads one message. The error never repeats what came.
pub(super) fn hear<T: DeserializeOwned>(from: impl Read) -> io::Result<T> {
    let mut line = Vec::new();
    BufReader::new(from.take(LONGEST)).read_until(b'\n', &mut line)?;
    // NOTE: our own design; an error of serde can hold a part of the text, which can be a password.
    serde_json::from_slice(&line).map_err(|_text| io::ErrorKind::InvalidData.into())
}
