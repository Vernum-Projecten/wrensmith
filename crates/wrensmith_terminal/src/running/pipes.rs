// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{Read as _, Write as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use wrensmith_process::{
    InTerminal, Programs, Start, StartError, TerminalInput, TerminalOutput, TerminalSize,
};

use super::Message;

/// How much is read at once.
const PART: usize = 16 * 1024;
/// How many parts wait for the screen. The program waits when there are more, and after Ctrl+C
/// only this much still comes.
const PARTS: usize = 16;
/// How much typed or pasted text waits for a program that does not read.
const WAITING: usize = 32 * 1024 * 1024;
/// How long the end is waited for before asking again. It costs one look in this time.
const AGAIN: Duration = Duration::from_hours(1);

/// Is a running program with the threads that read, write and wait for its end.
pub(super) struct Pipes {
    pub(super) terminal: Arc<InTerminal>,
    used: Sender<Vec<u8>>,
    input: Sender<Vec<u8>>,
    waiting: Arc<AtomicUsize>,
}

/// Starts a program and its threads.
pub(super) fn open(
    programs: &Programs,
    start: Start,
    size: TerminalSize,
    messages: &Sender<Message>,
) -> Result<Pipes, StartError> {
    let mut terminal = programs.start_in_terminal(start, size)?;
    let missing = || StartError::NoTerminal(std::io::ErrorKind::NotFound.into());
    let output = terminal.take_output().ok_or_else(missing)?;
    let to_program = terminal.take_input().ok_or_else(missing)?;
    let terminal = Arc::new(terminal);

    let (used, empty) = mpsc::channel();
    for _ in 0..PARTS {
        used.send(vec![0; PART])
            .map_err(|error| StartError::NoTerminal(std::io::Error::other(error)))?;
    }
    let to_screen = messages.clone();
    spawn("terminal output", move || read(output, &empty, &to_screen))?;

    let (input, typed) = mpsc::channel();
    let waiting = Arc::new(AtomicUsize::new(0));
    let theirs = Arc::clone(&waiting);
    spawn("terminal input", move || write(to_program, &typed, &theirs))?;

    let to_screen = messages.clone();
    let waited_for = Arc::clone(&terminal);
    spawn("terminal end", move || {
        let ended = std::iter::repeat_with(|| waited_for.wait(AGAIN))
            .flatten()
            .next();
        drop(waited_for);
        if let Some(ended) = ended {
            drop(to_screen.send(Message::Ended(ended)));
        }
    })?;
    Ok(Pipes {
        terminal,
        used,
        input,
        waiting,
    })
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), StartError> {
    thread::Builder::new()
        .name(name.into())
        .spawn(work)
        .map(drop)
        .map_err(StartError::NoTerminal)
}

fn read(mut output: TerminalOutput, empty: &Receiver<Vec<u8>>, screen: &Sender<Message>) {
    while let Ok(mut part) = empty.recv() {
        match output.read(&mut part) {
            Ok(0) => break,
            Ok(read) => {
                if screen.send(Message::Output(part, read)).is_err() {
                    return;
                }
            }
            Err(error) => {
                tracing::warn!(%error, "the output of a terminal ended early");
                break;
            }
        }
    }
    drop(screen.send(Message::OutputEnded));
}

fn write(mut program: TerminalInput, typed: &Receiver<Vec<u8>>, waiting: &AtomicUsize) {
    while let Ok(bytes) = typed.recv() {
        let result = program.write_all(&bytes);
        waiting.fetch_sub(bytes.len(), Ordering::Relaxed);
        if result.is_err() {
            // The program is gone, and the thread that waits for its end says so.
            return;
        }
    }
}

impl Pipes {
    /// Gives a buffer back after the screen took what was in it.
    pub(super) fn give_back(&self, part: Vec<u8>) {
        // NOTE: nobody needs it after the output ended.
        drop(self.used.send(part));
    }

    /// Sends bytes to the program. Drops them and says `false` when it has not read for very long.
    pub(super) fn type_in(&self, bytes: Vec<u8>) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let waiting = self.waiting.fetch_add(bytes.len(), Ordering::Relaxed);
        if waiting > WAITING {
            self.waiting.fetch_sub(bytes.len(), Ordering::Relaxed);
            return false;
        }
        // NOTE: the thread is only gone when the program is.
        drop(self.input.send(bytes));
        true
    }

    /// Ends what a program left behind. This can take as long as the limit, so it has a thread.
    pub(super) fn end_the_rest(&self, limit: Duration) {
        let terminal = Arc::clone(&self.terminal);
        let ended = spawn("terminal rest", move || end(&terminal, limit));
        if let Err(error) = ended {
            tracing::warn!(%error, "a program may have left something behind");
        }
    }
}

/// Ends a program and all that it started.
pub(super) fn end(terminal: &InTerminal, limit: Duration) {
    if let Err(error) = terminal.end(limit) {
        tracing::warn!(%error, "a program in a terminal did not end");
    }
}
