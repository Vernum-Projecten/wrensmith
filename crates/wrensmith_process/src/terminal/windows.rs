// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;
use std::io::{self, Read as _, Write as _};
use std::os::windows::io::RawHandle;
use std::os::windows::process::ExitStatusExt as _;
use std::path::Path;
use std::process::ExitStatus;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use alacritty_terminal::event::{OnResize as _, WindowSize};
use alacritty_terminal::tty::{self, ChildEvent, EventedPty as _, EventedReadWrite, Pty};
use polling::{Event, Events, PollMode, Poller};
use winsafe::{HPROCESS, co};

use super::{InTerminal, TerminalSize, command};
use crate::ending::{AdoptingJob, Ended};
use crate::environment::Environment;
use crate::launch::{Blueprint, EndError};
use crate::programs::StartError;

/// How much is read at once.
const PART: usize = 64 * 1024;
/// How many parts wait for whoever reads them. The program has to wait when there are more.
const PARTS: usize = 4;
/// How much input waits for the program.
const INPUT: usize = 64 * 1024;
/// How long nothing has to come after the end of a program. Windows draws its last words a moment
/// later, and has no sign for the end of them.
const QUIET: Duration = Duration::from_millis(100);
/// How long that may take when something that the program started goes on writing.
const LAST_WORDS: Duration = Duration::from_secs(2);
/// How long the system may take to end what is left.
const FORCED: Duration = Duration::from_secs(5);

/// Opens a terminal, starts a program in it and returns both.
///
/// `adopt` makes the program end with the app.
pub(crate) fn open(
    size: TerminalSize,
    blueprint: &Blueprint,
    is_batch: bool,
    of_the_app: &Environment,
    adopt: impl FnOnce(RawHandle, u32) -> io::Result<Arc<AdoptingJob>>,
) -> Result<InTerminal, StartError> {
    std::env::current_dir()
        .and_then(|folder| refuse_its_library(&folder))
        .map_err(StartError::NoTerminal)?;
    let options = command::options(blueprint, is_batch, of_the_app)?;
    let poller = Arc::new(Poller::new().map_err(StartError::NoTerminal)?);
    // The app may have been started without it, and the program would inherit that.
    wrensmith_console::hear_control_c().map_err(StartError::NoTerminal)?;
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the one place that starts programs in a terminal"
    )]
    let pty =
        tty::new(&options, window(size.allowed()), 0).map_err(|error| StartError::DidNotStart {
            program: blueprint.program.clone(),
            error,
        })?;
    let id = pty
        .child_watcher()
        .pid()
        .map_or(0, std::num::NonZeroU32::get);
    let job = adopt(pty.child_watcher().raw_handle().cast(), id).map_err(StartError::NoTerminal)?;
    let process = HPROCESS::OpenProcess(
        co::PROCESS::SYNCHRONIZE | co::PROCESS::QUERY_LIMITED_INFORMATION,
        false,
        id,
    )
    .map_err(|error| StartError::NoTerminal(io::Error::other(error)))?;
    let shared = Arc::new(Shared {
        poller,
        state: Mutex::default(),
        changed: Condvar::new(),
        job,
    });
    let (send, receive) = mpsc::sync_channel(PARTS);
    let theirs = Arc::clone(&shared);
    thread::Builder::new()
        .name("terminal".into())
        .spawn(move || serve(pty, &process, &theirs, &send))
        .map_err(StartError::NoTerminal)?;
    let output = Output {
        parts: Mutex::new(receive),
        part: io::Cursor::default(),
        shared: Arc::clone(&shared),
    };
    let input = Input(Arc::clone(&shared));
    let terminal = Terminal { shared, id };
    Ok(InTerminal::new(terminal, output, input))
}

/// Refuses a current folder with a library that `alacritty_terminal` would load.
///
/// It asks Windows for a `conpty.dll`, and Windows also looks in the current folder. That can be the
/// folder of a downloaded project, when a person starts the app there.
/// <https://learn.microsoft.com/en-us/windows/win32/dlls/dynamic-link-library-search-order>
fn refuse_its_library(folder: &Path) -> io::Result<()> {
    let library = folder.join("conpty.dll");
    match library.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err(io::Error::other(format!(
            "{} would run inside the app. Start the app from another folder",
            library.display()
        ))),
    }
}

fn window(size: TerminalSize) -> WindowSize {
    let of_one = |all: u16, count: u16| all.checked_div(count).unwrap_or_default();
    WindowSize {
        num_lines: size.lines,
        num_cols: size.columns,
        cell_width: of_one(size.width, size.columns),
        cell_height: of_one(size.height, size.lines),
    }
}

#[derive(Default)]
struct State {
    input: VecDeque<u8>,
    size: Option<TerminalSize>,
    stop: bool,
    ended: Option<Ended>,
    /// The thread is over, and the terminal is gone.
    gone: bool,
}

struct Shared {
    poller: Arc<Poller>,
    state: Mutex<State>,
    changed: Condvar,
    job: Arc<AdoptingJob>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets the thread look at the state and at the room for output.
    fn wake(&self) -> io::Result<()> {
        self.poller.notify()
    }

    fn stop(&self) {
        self.lock().stop = true;
        if let Err(error) = self.wake() {
            tracing::warn!(%error, "the terminal does not hear that it has to stop");
        }
    }

    fn wait(&self, limit: Duration, waits: impl Fn(&State) -> bool) -> Option<Ended> {
        self.changed
            .wait_timeout_while(self.lock(), limit, |state| waits(state))
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .ended
    }
}

/// Says that the terminal is gone when its thread ends, also when that was a panic.
struct Farewell<'a>(&'a Shared);

impl Drop for Farewell<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.ended.get_or_insert(Ended::Unknown);
        state.gone = true;
        drop(state);
        self.0.changed.notify_all();
    }
}

/// Brings input and output between the program and the app until the program is gone.
fn serve(mut pty: Pty, process: &HPROCESS, shared: &Shared, output: &SyncSender<Vec<u8>>) {
    let _farewell = Farewell(shared);
    if let Err(error) = serve_until_the_end(&mut pty, shared, output) {
        tracing::warn!(%error, "a terminal stopped");
    }
    match close(pty, process, shared) {
        Ok(ended) => drop(shared.lock().ended.get_or_insert(ended)),
        Err(error) => tracing::warn!(%error, "a terminal was not closed as it should"),
    }
}

/// Closes the terminal, which asks the program to end, and returns how it did.
///
/// Before Windows 11 24H2 closing waits until somebody has read all that the program still writes,
/// and since then it returns while the program may still save its work. So this goes on until the
/// program is gone. [`Terminal::end`] ends one that takes too long. Another thread closes it, and this one reads. `Pty` drops both ends at once, so its reader is taken
/// out and an empty one put in.
/// <https://learn.microsoft.com/en-us/windows/console/closepseudoconsole>
fn close(mut pty: Pty, process: &HPROCESS, shared: &Shared) -> io::Result<Ended> {
    type Reader = <Pty as EventedReadWrite>::Reader;
    let (nothing, _) = miow::pipe::anonymous(0)?;
    let mut reader = std::mem::replace(pty.reader(), Reader::new(nothing, 1));
    let poller = Arc::clone(&shared.poller);
    let closing = thread::Builder::new()
        .name("closing a terminal".into())
        .spawn(move || {
            drop(pty);
            // The other thread also looks by itself.
            drop(poller.notify());
        })?;
    let mut events = Events::new();
    let mut part = vec![0; PART];
    while !closing.is_finished()
        || process
            .WaitForSingleObject(Some(0))
            .map_err(io::Error::other)?
            == co::WAIT::TIMEOUT
    {
        while reader.read(&mut part)? > 0 {}
        events.clear();
        shared.poller.wait(&mut events, Some(QUIET))?;
    }
    let code = process.GetExitCodeProcess().map_err(io::Error::other)?;
    Ok(Ended::from_status(ExitStatus::from_raw(code)))
}

fn serve_until_the_end(
    pty: &mut Pty,
    shared: &Shared,
    output: &SyncSender<Vec<u8>>,
) -> io::Result<()> {
    // On Windows this registers for the first time too. The other method is not safe.
    pty.reregister(&shared.poller, Event::all(0), PollMode::Level)?;
    let mut events = Events::new();
    let mut held: Option<Vec<u8>> = None;
    let mut over: Option<(Instant, Instant)> = None;
    // A program that never stops writing has more each time. What the person does still has its turn
    // between two parts.
    let mut has_more = false;
    loop {
        events.clear();
        let wait = if has_more {
            Some(Duration::ZERO)
        } else {
            over.map(|_| QUIET)
        };
        shared.poller.wait(&mut events, wait)?;
        if over.is_none()
            && let Some(ChildEvent::Exited(status)) = pty.next_child_event()
        {
            let now = Instant::now();
            over = Some((now, now));
            shared.lock().ended = Some(status.map_or(Ended::Unknown, Ended::from_status));
        }
        let size = {
            let mut state = shared.lock();
            if state.stop {
                return Ok(());
            }
            write(pty, &mut state.input)?;
            state.size.take()
        };
        shared.changed.notify_all();
        if let (Some(size), None) = (size, over) {
            resize(pty, size);
        }

        has_more = false;
        let mut came = false;
        if held.is_none() {
            let mut part = vec![0; PART];
            let read = pty.reader().read(&mut part)?;
            if read > 0 {
                came = true;
                part.truncate(read);
                held = Some(part);
            }
        }
        if let Some(part) = held.take() {
            match output.try_send(part) {
                Ok(()) => has_more = true,
                // Whoever reads wakes this thread when there is room.
                Err(TrySendError::Full(part)) => held = Some(part),
                Err(TrySendError::Disconnected(_)) => return Ok(()),
            }
        }
        if let Some((begun, last)) = &mut over {
            if came || held.is_some() {
                *last = Instant::now();
            }
            if held.is_none() && (last.elapsed() >= QUIET || begun.elapsed() >= LAST_WORDS) {
                return Ok(());
            }
        }
    }
}

/// Tells Windows the size.
///
/// `alacritty_terminal` panics when Windows refuses it, as after a console that ended by itself. The
/// old size is no reason to lose the terminal.
fn resize(pty: &mut Pty, size: TerminalSize) {
    let resized = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pty.on_resize(window(size));
    }));
    if resized.is_err() {
        tracing::warn!("Windows refused the size of a terminal");
    }
}

fn write(pty: &mut Pty, input: &mut VecDeque<u8>) -> io::Result<()> {
    while !input.is_empty() {
        let (first, _) = input.as_slices();
        let written = pty.writer().write(first)?;
        if written == 0 {
            // The poller tells when there is room again.
            return Ok(());
        }
        input.drain(..written);
    }
    Ok(())
}

pub(super) struct Terminal {
    shared: Arc<Shared>,
    id: u32,
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terminal")
            .field("id", &self.id)
            .field("ended", &self.ended())
            .finish_non_exhaustive()
    }
}

impl Terminal {
    pub(super) fn resize(&self, size: TerminalSize) -> io::Result<()> {
        self.shared.lock().size = Some(size);
        self.shared.wake()
    }

    pub(super) fn ended(&self) -> Option<Ended> {
        self.shared.lock().ended
    }

    pub(super) fn wait(&self, limit: Duration) -> Option<Ended> {
        self.shared.wait(limit, |state| state.ended.is_none())
    }

    pub(super) fn end(&self, limit: Duration) -> Result<Ended, EndError> {
        if !limit.is_zero() {
            // Without its terminal, a program is asked to end.
            self.shared.stop();
            self.shared.wait(limit, |state| !state.gone);
        }
        self.shared.job.end();
        self.shared.stop();
        self.shared.wait(FORCED, |state| !state.gone);
        let state = self.shared.lock();
        match state.ended {
            Some(ended) if state.gone => Ok(ended),
            _ => Err(EndError::StillRunning),
        }
    }

    /// Windows does not tell which program reads the console.
    #[expect(clippy::unused_self, reason = "the other systems need it")]
    pub(super) fn foreground(&self) -> Option<u32> {
        None
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.shared.job.end();
        self.shared.stop();
    }
}

pub(super) struct Output {
    /// The lock is only there so that the terminal can be shared. Nobody waits for it.
    parts: Mutex<Receiver<Vec<u8>>>,
    part: io::Cursor<Vec<u8>>,
    shared: Arc<Shared>,
}

impl Output {
    pub(super) fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let read = self.part.read(buffer)?;
            if read > 0 || buffer.is_empty() {
                return Ok(read);
            }
            let parts = self.parts.get_mut().unwrap_or_else(PoisonError::into_inner);
            let Ok(part) = parts.recv() else {
                return Ok(0);
            };
            self.part = io::Cursor::new(part);
            self.shared.wake()?;
        }
    }
}

pub(super) struct Input(Arc<Shared>);

impl Input {
    pub(super) fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let shared = &self.0;
        let mut state = shared
            .changed
            .wait_while(shared.lock(), |state| {
                state.input.len() >= INPUT && !state.stop && !state.gone
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.stop || state.gone {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let room = INPUT.saturating_sub(state.input.len()).min(buffer.len());
        let part = buffer.get(..room).unwrap_or_default();
        state.input.extend(part);
        drop(state);
        shared.wake()?;
        Ok(room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_of_a_project_is_refused() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        refuse_its_library(folder.path())?;
        std::fs::write(folder.path().join("ConPTY.dll"), "")?;
        refuse_its_library(folder.path()).unwrap_err();
        Ok(())
    }
}
