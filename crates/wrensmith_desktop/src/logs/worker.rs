// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::LogProblem;
use super::files::LogFiles;
use crate::home::HomeHider;

/// This many lines wait while the disk is slow. Later ones are counted and dropped.
const WAITING: usize = 4096;

/// The rest of a longer line is cut off.
const LONGEST_LINE: usize = 8 * 1024;

pub(super) enum Message {
    Line(String),
    /// Answer when everything before this is written.
    Flush(SyncSender<()>),
}

/// What the threads that log and the one that writes both know.
#[derive(Debug, Default)]
pub(super) struct Shared {
    lost: AtomicU64,
    problem: Mutex<Option<LogProblem>>,
    has_lines: AtomicBool,
}

impl Shared {
    /// Whether a line reached the file.
    pub(super) fn has_lines(&self) -> bool {
        self.has_lines.load(Ordering::Acquire)
    }

    pub(super) fn problem(&self) -> Option<LogProblem> {
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_problem(&self, problem: Option<LogProblem>) {
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner) = problem;
    }

    fn lose_one(&self) {
        self.lost.fetch_add(1, Ordering::Relaxed);
    }
}

/// Starts the thread that writes. It ends when nobody can send any more.
pub(super) fn start(files: LogFiles, shared: &Arc<Shared>) -> SyncSender<Message> {
    let (sender, receiver) = sync_channel(WAITING);
    let worker = {
        let shared = Arc::clone(shared);
        move || write_all(files, &receiver, &shared)
    };
    if let Err(error) = thread::Builder::new().name("logs".to_owned()).spawn(worker) {
        shared.set_problem(Some(LogProblem(error.kind())));
    }
    sender
}

fn write_all(mut files: LogFiles, receiver: &Receiver<Message>, shared: &Shared) {
    for message in receiver {
        match message {
            Message::Line(line) => match write_one(&mut files, &line, shared) {
                Ok(()) => {
                    shared.has_lines.store(true, Ordering::Release);
                    shared.set_problem(None);
                }
                Err(error) => {
                    shared.lose_one();
                    shared.set_problem(Some(LogProblem(error.kind())));
                }
            },
            // Who asked may have stopped waiting.
            Message::Flush(done) => drop(done.try_send(())),
        }
    }
}

fn write_one(files: &mut LogFiles, line: &str, shared: &Shared) -> io::Result<()> {
    let lost = shared.lost.load(Ordering::Relaxed);
    if lost > 0 {
        files.write(&format!("{lost} lines are missing here\n"))?;
        shared.lost.fetch_sub(lost, Ordering::Relaxed);
    }
    files.write(line)
}

/// Asks for everything so far to be written, and waits at most for `limit`.
pub(super) fn flush(sender: &SyncSender<Message>, limit: Duration) {
    let end = Instant::now().checked_add(limit);
    let (done, finished) = sync_channel(1);
    let mut message = Message::Flush(done);
    loop {
        match sender.try_send(message) {
            Ok(()) => break,
            Err(TrySendError::Disconnected(_)) => return,
            Err(TrySendError::Full(back)) => message = back,
        }
        if end.is_some_and(|end| Instant::now() >= end) {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    let left = end.map_or(limit, |end| end.saturating_duration_since(Instant::now()));
    // The end of the app or of a crash goes on, also when the disk is too slow.
    match finished.recv_timeout(left) {
        Ok(()) | Err(_) => {}
    }
}

/// Takes whole lines from the thread that logs, and never waits.
#[derive(Clone, Debug)]
pub(super) struct Lines {
    sender: SyncSender<Message>,
    shared: Arc<Shared>,
    hider: Arc<HomeHider>,
}

impl Lines {
    pub(super) fn new(sender: SyncSender<Message>, shared: Arc<Shared>, hider: HomeHider) -> Self {
        Self {
            sender,
            shared,
            hider: Arc::new(hider),
        }
    }
}

impl io::Write for Lines {
    /// Takes one event. The formatter gives each event in one call.
    fn write(&mut self, event: &[u8]) -> io::Result<usize> {
        let line = tidy(event, &self.hider);
        if self.sender.try_send(Message::Line(line)).is_err() {
            self.shared.lose_one();
        }
        Ok(event.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Makes one line of limited length, without the name of the user.
pub(super) fn tidy(event: &[u8], hider: &HomeHider) -> String {
    let text = String::from_utf8_lossy(event);
    // An event of two lines would look like two events.
    let text = text.trim_end().replace('\n', "\\n").replace('\r', "\\r");
    let mut line = hider.hide(&text);
    if line.len() > LONGEST_LINE {
        line.truncate(line.floor_char_boundary(LONGEST_LINE));
        line.push_str(" (cut off)");
    }
    line.push('\n');
    line
}
