// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::io::{self, Read, Write};

use super::Kept;

/// Says what a program can read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Input {
    /// Nothing. A program that asks a question gets the end of its input.
    #[default]
    Nothing,
    /// What the app writes to [`Running::take_input`](crate::Running::take_input).
    Open,
}

/// Says what happens with the output of a program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Output {
    /// It is thrown away.
    #[default]
    Ignore,
    /// It is read in the background, and the last part is kept.
    ///
    /// The program never waits. What nobody took in time is lost, and [`KeptText::lost`] says
    /// how much that was.
    ///
    /// [`KeptText::lost`]: crate::KeptText::lost
    Keep {
        /// The most that is kept.
        bytes: usize,
    },
    /// The app reads it itself, as for a protocol.
    ///
    /// Nothing is lost. A program that writes faster than the app reads has to wait.
    Direct,
}

/// Is one output of a program that runs.
#[derive(Debug)]
pub(crate) enum Channel {
    Ignored,
    Kept(Kept),
    Direct(Option<Pipe>),
}

impl Channel {
    pub(super) fn new(wanted: Output, pipe: Option<Box<dyn Read + Send>>) -> io::Result<Self> {
        match (wanted, pipe) {
            (Output::Keep { bytes }, Some(pipe)) => Ok(Self::Kept(Kept::reading(pipe, bytes)?)),
            (Output::Direct, Some(pipe)) => Ok(Self::Direct(Some(Pipe(pipe)))),
            (Output::Ignore, _) | (_, None) => Ok(Self::Ignored),
        }
    }

    pub(crate) fn kept(&self) -> Option<&Kept> {
        match self {
            Self::Kept(kept) => Some(kept),
            Self::Ignored | Self::Direct(_) => None,
        }
    }

    pub(crate) fn take_pipe(&mut self) -> Option<Pipe> {
        match self {
            Self::Direct(pipe) => pipe.take(),
            Self::Ignored | Self::Kept(_) => None,
        }
    }
}

/// Reads the output of a program as it comes.
///
/// It is untrusted: limit how much you take of it.
pub struct Pipe(Box<dyn Read + Send>);

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl fmt::Debug for Pipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pipe")
    }
}

/// Writes to the input of a program. Dropping it ends that input.
#[derive(Debug)]
pub struct PipeWriter(pub(super) std::process::ChildStdin);

impl Write for PipeWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
