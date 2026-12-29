// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The version of the messages. An app of another version is asked to end first.
pub(super) const VERSION: u32 = 1;

/// A file manager can open many files at once, and nobody needs more than this.
const MOST_PATHS: usize = 64;

/// The longest activation token that is passed on.
const LONGEST_TOKEN: usize = 1024;

/// The longest that a second process can ask the first one to wait.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// What a start of the app was asked to do. Without a path, the app only comes to the front.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Request {
    open: Vec<PathBuf>,
    activation_token: Option<String>,
}

/// The request cannot be handed over.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RequestError {
    /// A path is empty, or the current folder is gone.
    #[error("{} cannot be made into a full path", .path.display())]
    Path {
        /// The path that was asked for.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// There are too many paths.
    #[error("at most {MOST_PATHS} files can be opened at once")]
    TooMany,
}

impl Request {
    /// Asks to open these folders and files.
    ///
    /// A path that is not complete starts at the current folder of this process, because the
    /// first process has another one. It is not looked up.
    ///
    /// # Errors
    ///
    /// Returns an error for an empty path and for more than 64 paths.
    pub fn open(paths: impl IntoIterator<Item = PathBuf>) -> Result<Self, RequestError> {
        let mut open = Vec::new();
        for path in paths {
            if open.len() == MOST_PATHS {
                return Err(RequestError::TooMany);
            }
            match std::path::absolute(&path) {
                Ok(absolute) => open.push(absolute),
                Err(source) => return Err(RequestError::Path { path, source }),
            }
        }
        Ok(Self {
            open,
            activation_token: None,
        })
    }

    /// Adds the token that lets the first process come to the front on Wayland.
    ///
    /// A desktop gives it to a new process in `XDG_ACTIVATION_TOKEN`. A token that is too
    /// long to be real is left out.
    #[must_use]
    pub fn with_activation_token(self, token: Option<String>) -> Self {
        Self {
            activation_token: token.filter(|token| token.len() <= LONGEST_TOKEN),
            ..self
        }
    }

    /// Returns the complete paths to open. They come from another process, so check them as
    /// any path that a person gives.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.open.iter().map(PathBuf::as_path)
    }

    /// Returns the token for coming to the front on Wayland.
    #[must_use]
    pub fn activation_token(&self) -> Option<&str> {
        self.activation_token.as_deref()
    }
}

/// The part that every version of a message has.
#[derive(Deserialize)]
struct AnyVersion {
    version: u32,
}

#[derive(Deserialize, Serialize)]
struct RequestMessage {
    version: u32,
    /// How long the second process still waits.
    wait_milliseconds: u64,
    /// In the form of the system, because a name may be no Unicode.
    open: Vec<OsString>,
    activation_token: Option<String>,
}

/// What the first process says to a request.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Answer {
    Taken,
    /// The interface did not take it in time.
    NotTaken,
    /// The message has another version.
    OtherVersion,
    NotUnderstood,
}

#[derive(Deserialize, Serialize)]
struct AnswerMessage {
    version: u32,
    answer: Answer,
    process: u32,
}

pub(super) fn write_request(request: &Request, wait: Duration) -> serde_json::Result<Vec<u8>> {
    serde_json::to_vec(&RequestMessage {
        version: VERSION,
        wait_milliseconds: u64::try_from(wait.as_millis()).unwrap_or(u64::MAX),
        open: request.open.iter().map(OsString::from).collect(),
        activation_token: request.activation_token.clone(),
    })
}

/// Checks a request as if a stranger sent it.
pub(super) fn read_request(message: &[u8]) -> Result<(Request, Duration), Answer> {
    // NOTE: our own design; the second process only needs to know that it was not understood.
    let any: AnyVersion = parse(message).ok_or(Answer::NotUnderstood)?;
    if any.version != VERSION {
        return Err(Answer::OtherVersion);
    }
    let found: RequestMessage = parse(message).ok_or(Answer::NotUnderstood)?;
    let open: Vec<PathBuf> = found.open.into_iter().map(PathBuf::from).collect();
    let token_fits = found
        .activation_token
        .as_ref()
        .is_none_or(|token| token.len() <= LONGEST_TOKEN);
    if open.len() > MOST_PATHS || !open.iter().all(|path| path.is_absolute()) || !token_fits {
        return Err(Answer::NotUnderstood);
    }
    let request = Request {
        open,
        activation_token: found.activation_token,
    };
    let wait = Duration::from_millis(found.wait_milliseconds).min(LONGEST_WAIT);
    Ok((request, wait))
}

pub(super) fn write_answer(answer: Answer, process: u32) -> serde_json::Result<Vec<u8>> {
    serde_json::to_vec(&AnswerMessage {
        version: VERSION,
        answer,
        process,
    })
}

/// Reads the answer and the number of the process that gave it.
pub(super) fn read_answer(message: &[u8]) -> Option<(Answer, u32)> {
    let found: AnswerMessage = parse(message)?;
    Some((found.answer, found.process))
}

fn parse<'a, T: Deserialize<'a>>(message: &'a [u8]) -> Option<T> {
    // NOTE: our own design; the reason would repeat parts of a message that we do not trust.
    serde_json::from_slice(message).ok()
}
