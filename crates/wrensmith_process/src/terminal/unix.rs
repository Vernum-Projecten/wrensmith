// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::File;
use std::io::{self, PipeReader, PipeWriter, Read as _, Write as _};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::{Mode, OFlags};
use rustix::io::{Errno, FdFlags};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{InputModes, OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};

use super::{InTerminal, TerminalSize};
use crate::ending::Ended;
use crate::launch::{EndError, Life, Started};

/// Opens a terminal, starts a program in it and returns both.
///
/// `start` gets the end for the program, and returns `None` when the app is closing.
pub(crate) fn open<E>(
    size: TerminalSize,
    failed: impl Fn(io::Error) -> E,
    start: impl FnOnce(&OwnedFd) -> Result<Option<Started>, E>,
) -> Result<Option<InTerminal>, E> {
    let (ours, theirs) = pair(size.allowed()).map_err(&failed)?;
    let (stopped, stop) = io::pipe().map_err(&failed)?;
    // Everything that can fail comes before the program.
    let output = Output(End::new(&ours, &stopped).map_err(&failed)?);
    let input = Input(End::new(&ours, &stopped).map_err(&failed)?);
    let Some(started) = start(&theirs)? else {
        return Ok(None);
    };
    #[cfg(target_os = "macos")]
    started.life.keep(theirs);
    #[cfg(not(target_os = "macos"))]
    drop(theirs);
    let terminal = Terminal {
        life: started.life,
        ours,
        _stop: stop,
    };
    Ok(Some(InTerminal::new(terminal, output, input)))
}

/// Makes the two ends of a terminal: the one that we show, and the one for the program.
///
/// <https://man7.org/linux/man-pages/man7/pty.7.html>
fn pair(size: TerminalSize) -> io::Result<(File, OwnedFd)> {
    let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    // Another program that starts right now must not get it.
    rustix::io::fcntl_setfd(&ours, FdFlags::CLOEXEC)?;
    grantpt(&ours)?;
    unlockpt(&ours)?;
    let name = ptsname(&ours, Vec::new())?;
    let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
    let theirs = rustix::fs::open(name, flags, Mode::empty())?;
    // The system deletes whole characters of UTF-8 when a person edits a line.
    let mut modes = tcgetattr(&theirs)?;
    modes.input_modes.insert(InputModes::IUTF8);
    tcsetattr(&theirs, OptionalActions::Now, &modes)?;
    resize(&ours, size)?;
    let flags = rustix::fs::fcntl_getfl(&ours)?;
    rustix::fs::fcntl_setfl(&ours, flags | OFlags::NONBLOCK)?;
    Ok((ours.into(), theirs))
}

fn resize(terminal: impl AsFd, size: TerminalSize) -> io::Result<()> {
    Ok(tcsetwinsize(
        terminal,
        Winsize {
            ws_row: size.lines,
            ws_col: size.columns,
            ws_xpixel: size.width,
            ws_ypixel: size.height,
        },
    )?)
}

pub(super) struct Terminal {
    life: Arc<Life>,
    ours: File,
    /// Its end tells the reader and the writer to stop, also when a program that got away still has
    /// the terminal.
    _stop: PipeWriter,
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.life.fmt(f)
    }
}

impl Terminal {
    /// <https://pubs.opengroup.org/onlinepubs/9799919799/functions/tcgetpgrp.html>
    pub(super) fn foreground(&self) -> Option<u32> {
        let group = rustix::termios::tcgetpgrp(&self.ours).ok()?;
        u32::try_from(group.as_raw_nonzero().get()).ok()
    }

    pub(super) fn resize(&self, size: TerminalSize) -> io::Result<()> {
        resize(&self.ours, size)
    }

    pub(super) fn ended(&self) -> Option<Ended> {
        self.life.ended()
    }

    pub(super) fn wait(&self, limit: Duration) -> Option<Ended> {
        self.life.wait(limit)
    }

    pub(super) fn end(&self, limit: Duration) -> Result<Ended, EndError> {
        self.life.end(limit)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        crate::programs::end_in_the_background(&self.life);
    }
}

/// Is our end of the terminal, for one thread that waits for it.
struct End {
    terminal: File,
    stopped: PipeReader,
}

impl End {
    fn new(terminal: &File, stopped: &PipeReader) -> io::Result<Self> {
        Ok(Self {
            terminal: terminal.try_clone()?,
            stopped: stopped.try_clone()?,
        })
    }

    /// Waits until the terminal can go on, and says whether it was stopped.
    fn wait(&self, wanted: PollFlags) -> io::Result<bool> {
        loop {
            let mut both = [
                PollFd::new(&self.terminal, wanted),
                PollFd::new(&self.stopped, PollFlags::IN),
            ];
            match poll(&mut both, None) {
                Ok(_) => {
                    let [_, stopped] = both;
                    return Ok(!stopped.revents().is_empty());
                }
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

pub(super) struct Output(End);

impl Output {
    pub(super) fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.0.wait(PollFlags::IN)? {
                return Ok(0);
            }
            match self.0.terminal.read(buffer) {
                // Linux says this when nobody has the other end any more.
                // https://man7.org/linux/man-pages/man7/pty.7.html
                Err(error) if error.raw_os_error() == Some(Errno::IO.raw_os_error()) => {
                    return Ok(0);
                }
                Err(error) if may_go_on(&error) => {}
                result => return result,
            }
        }
    }
}

pub(super) struct Input(End);

impl Input {
    pub(super) fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        loop {
            if self.0.wait(PollFlags::OUT)? {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            match self.0.terminal.write(buffer) {
                Err(error) if may_go_on(&error) => {}
                result => return result,
            }
        }
    }
}

fn may_go_on(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
    )
}
