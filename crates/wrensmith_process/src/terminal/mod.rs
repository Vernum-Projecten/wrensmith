// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A program whose input and output is a terminal, for as long as the app shows it.
//!
//! - `unix`: a pseudo-terminal of macOS and Linux
//! - `windows`: a pseudo-console of Windows, which is called `ConPTY`
//! - `command`: the line that Windows gets for a program

#[cfg(windows)]
mod command;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::fmt;
use std::io::{self, Read, Write};
use std::time::Duration;

#[cfg(unix)]
pub(crate) use unix::open;
#[cfg(unix)]
use unix::{Input, Output, Terminal};
#[cfg(windows)]
pub(crate) use windows::open;
#[cfg(windows)]
use windows::{Input, Output, Terminal};

use crate::ending::Ended;
use crate::launch::EndError;

/// Says how large a terminal is.
///
/// Zero lines or columns become one, because no program can work with none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalSize {
    /// How many signs fit beside each other.
    pub columns: u16,
    /// How many lines are shown.
    pub lines: u16,
    /// The width of all columns together in pixels of the screen, or zero when nobody knows.
    pub width: u16,
    /// The height of all lines together in pixels of the screen, or zero when nobody knows.
    pub height: u16,
}

impl TerminalSize {
    /// Windows takes no number above this one.
    const MOST: u16 = 0x7fff;

    fn allowed(self) -> Self {
        Self {
            columns: self.columns.clamp(1, Self::MOST),
            lines: self.lines.clamp(1, Self::MOST),
            ..self
        }
    }
}

/// Is a program that runs in a terminal. Dropping it ends the program at once.
///
/// [`InTerminal::wait`] and [`InTerminal::end`] wait, so call them outside the interface thread.
/// The other methods and dropping this never wait.
#[derive(Debug)]
#[must_use = "dropping it ends the program"]
pub struct InTerminal {
    terminal: Terminal,
    output: Option<TerminalOutput>,
    input: Option<TerminalInput>,
}

impl InTerminal {
    fn new(terminal: Terminal, output: Output, input: Input) -> Self {
        Self {
            terminal,
            output: Some(TerminalOutput(output)),
            input: Some(TerminalInput(input)),
        }
    }

    /// Returns the number that the system gave the program.
    ///
    /// Only show it. The system gives it to another program later.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.terminal.id()
    }

    /// Takes what the program writes. There is one of it.
    pub fn take_output(&mut self) -> Option<TerminalOutput> {
        self.output.take()
    }

    /// Takes the place to write what the person types. There is one of it.
    pub fn take_input(&mut self) -> Option<TerminalInput> {
        self.input.take()
    }

    /// Tells the program that the terminal has another size.
    ///
    /// # Errors
    ///
    /// Returns the error of the system, for example when the program is gone.
    pub fn resize(&self, size: TerminalSize) -> io::Result<()> {
        self.terminal.resize(size.allowed())
    }

    /// Returns how the program ended, or `None` while it runs.
    ///
    /// Something that it started can still run. That ends with this value or with the app.
    #[must_use]
    pub fn ended(&self) -> Option<Ended> {
        self.terminal.ended()
    }

    /// Waits until the program ends, and returns `None` when it still runs after `limit`.
    ///
    /// Something has to read the output meanwhile. A program only ends when its last words are read.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> Option<Ended> {
        self.terminal.wait(limit)
    }

    /// Takes the terminal away from the program, as when a person closes it.
    ///
    /// The program and everything that it started may save its work until `limit`. The system ends
    /// what is left.
    ///
    /// # Errors
    ///
    /// Returns an [`EndError`] when a process stays or the processes cannot be listed.
    pub fn end(&self, limit: Duration) -> Result<Ended, EndError> {
        self.terminal.end(limit)
    }

    /// Returns the variables that the program should not have, and has.
    ///
    /// Only Windows has any. The terminal there gives a program every variable of the app, and has
    /// no way to leave one out.
    #[must_use]
    pub fn left_out(&self) -> &[std::ffi::OsString] {
        self.terminal.left_out()
    }
}

/// Reads what a program in a terminal writes.
///
/// It is untrusted. A program that writes faster than this is read has to wait. The end comes when
/// nothing has the terminal any more, or when the [`InTerminal`] is dropped.
pub struct TerminalOutput(Output);

impl Read for TerminalOutput {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl fmt::Debug for TerminalOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TerminalOutput")
    }
}

/// Writes to a program in a terminal, as a keyboard does.
///
/// It waits while the program takes nothing, and returns an error once the [`InTerminal`] is dropped.
pub struct TerminalInput(Input);

impl Write for TerminalInput {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl fmt::Debug for TerminalInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TerminalInput")
    }
}
