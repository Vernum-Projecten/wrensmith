// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
#[cfg(target_os = "macos")]
use std::os::fd::OwnedFd;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[cfg(windows)]
use super::{Blueprint, Input, Output};
use crate::ending::Ended;
#[cfg(unix)]
use crate::ending::{Force, Kin};

/// How long the system may take to end a process that it has to end.
const FORCED: Duration = Duration::from_secs(5);
/// How long to wait before the system is told again.
const FORCED_PAUSE: Duration = Duration::from_millis(50);
/// How often to look whether the children of a program that ended are gone.
const CALM: Duration = Duration::from_secs(2);
/// How old a list may be for such a look. Programs that wait together share one this way.
#[cfg(unix)]
const CALM_AGE: Duration = Duration::from_secs(1);
/// The same, while someone waits for it. The pause grows between the two.
const IN_A_HURRY: [Duration; 2] = [Duration::from_millis(10), Duration::from_millis(100)];

/// Says why a program could not be ended.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EndError {
    /// The system did not end every process.
    #[error("the program is still running after the system was told to end it")]
    StillRunning,
    /// The list of processes could not be read, or the job could not be ended.
    #[error("the processes of the program could not be found")]
    System(#[from] io::Error),
}

/// Says how far a program is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Running,
    /// The program ended, and something that it started still runs.
    ChildrenLeft(Ended),
    Gone(Ended),
}

#[derive(Debug)]
struct State {
    stage: Stage,
    hurry: bool,
}

type OnChange = Box<dyn Fn() + Send + Sync>;

/// Waits for one program and ends it.
pub(crate) struct Life {
    id: u32,
    state: Mutex<State>,
    changed: Condvar,
    on_change: OnChange,
    #[cfg(unix)]
    kin: Mutex<Kin>,
    /// A shell in a terminal ends when the terminal goes away, and ignores the other question.
    #[cfg(unix)]
    in_terminal: bool,
    #[cfg(target_os = "macos")]
    terminal: Mutex<Option<OwnedFd>>,
    #[cfg(windows)]
    group: crate::ending::Group,
}

impl std::fmt::Debug for Life {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Life")
            .field("id", &self.id)
            .field("stage", &self.stage())
            .finish_non_exhaustive()
    }
}

impl Life {
    pub(super) fn new(
        id: u32,
        #[cfg(unix)] kin: Kin,
        #[cfg(unix)] in_terminal: bool,
        #[cfg(windows)] group: crate::ending::Group,
        on_change: OnChange,
    ) -> Self {
        Self {
            id,
            state: Mutex::new(State {
                stage: Stage::Running,
                hurry: false,
            }),
            changed: Condvar::new(),
            on_change,
            #[cfg(unix)]
            kin: Mutex::new(kin),
            #[cfg(unix)]
            in_terminal,
            #[cfg(target_os = "macos")]
            terminal: Mutex::default(),
            #[cfg(windows)]
            group,
        }
    }

    pub(crate) fn id(&self) -> u32 {
        self.id
    }

    pub(crate) fn stage(&self) -> Stage {
        self.lock().stage
    }

    /// Returns how the program itself ended, or `None` while it runs.
    pub(crate) fn ended(&self) -> Option<Ended> {
        match self.stage() {
            Stage::Running => None,
            Stage::ChildrenLeft(ended) | Stage::Gone(ended) => Some(ended),
        }
    }

    /// Waits for the program itself, or until the time is up.
    pub(crate) fn wait(&self, limit: Duration) -> Option<Ended> {
        self.wait_while(limit, |stage| stage == Stage::Running);
        self.ended()
    }

    /// Ends the program and everything that it started.
    ///
    /// It is asked first. What is left after `limit` is ended by the system.
    pub(crate) fn end(&self, limit: Duration) -> Result<Ended, EndError> {
        self.end_with(limit, || self.ask(), || self.force())
    }

    fn end_with(
        &self,
        limit: Duration,
        ask: impl FnOnce() -> io::Result<()>,
        force: impl Fn() -> io::Result<()>,
    ) -> Result<Ended, EndError> {
        #[cfg(target_os = "macos")]
        self.let_go_of_the_terminal();
        self.lock().hurry = true;
        self.changed.notify_all();
        let waits = |stage| !matches!(stage, Stage::Gone(_));
        if !limit.is_zero() && waits(self.stage()) {
            match ask() {
                Ok(()) => self.wait_while(limit, waits),
                // Nobody heard the question, so there is nothing to wait for.
                Err(error) => tracing::warn!(%error, "a program could not be asked to end"),
            }
        }
        let begun = Instant::now();
        loop {
            if let Stage::Gone(ended) = self.stage() {
                return Ok(ended);
            }
            let forced = force();
            self.wait_while(FORCED_PAUSE, waits);
            if begun.elapsed() > FORCED && waits(self.stage()) {
                return Err(forced.map_or_else(EndError::System, |()| EndError::StillRunning));
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_while(&self, limit: Duration, waits: impl Fn(Stage) -> bool) {
        drop(
            self.changed
                .wait_timeout_while(self.lock(), limit, |state| waits(state.stage))
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

    /// Tells everyone who waits. `on_change` comes later, because it can take longer.
    fn reached(&self, stage: Stage) {
        self.lock().stage = stage;
        self.changed.notify_all();
        #[cfg(target_os = "macos")]
        self.let_go_of_the_terminal();
    }
}

#[cfg(target_os = "macos")]
impl Life {
    /// Keeps the program's end of a terminal open until the program ended.
    ///
    /// Without it, macOS drops the last words of a program when nobody read them a second after it
    /// ended. With it, the program ends when its words are read.
    pub(crate) fn keep(&self, terminal: OwnedFd) {
        *self.terminal() = Some(terminal);
        if self.ended().is_some() {
            self.let_go_of_the_terminal();
        }
    }

    /// The system does not end a program whose words wait, so this comes before ending it.
    fn let_go_of_the_terminal(&self) {
        let terminal = self.terminal().take();
        drop(terminal);
    }

    fn terminal(&self) -> MutexGuard<'_, Option<OwnedFd>> {
        self.terminal.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(unix)]
impl Life {
    pub(crate) fn kin(&self) -> MutexGuard<'_, Kin> {
        self.kin.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask(&self) -> io::Result<()> {
        self.kin().signal(if self.in_terminal {
            Force::HangUp
        } else {
            Force::Ask
        })
    }

    fn force(&self) -> io::Result<()> {
        self.kin().signal(Force::End)
    }

    /// Follows the program until nothing of it is left.
    ///
    /// The program is only collected after everything in its session is gone. Until then its
    /// number belongs to nobody else, so a process that starts another one and ends right
    /// away is still found. The system shows it as a program that ended, with no memory.
    pub(super) fn follow(&self) {
        let mut ended = wait_for_the_end(self.id);
        self.reached(Stage::ChildrenLeft(ended));
        let mut told = false;
        let [mut hurry, slowest] = IN_A_HURRY;
        // Only a list from after the end shows what the program left.
        let mut moment = Instant::now();
        loop {
            let (left, changed) = {
                let mut kin = self.kin();
                let before: Vec<_> = kin.known().collect();
                let left = kin.look_since(moment);
                (left, !kin.known().eq(before))
            };
            match left {
                Ok(false) => break,
                Ok(true) => {}
                Err(error) => tracing::warn!(%error, "the processes cannot be listed"),
            }
            if changed || !told {
                told = true;
                (self.on_change)();
            }
            let age = if self.pause(hurry) {
                hurry = (hurry * 2).min(slowest);
                IN_A_HURRY[0]
            } else {
                CALM_AGE
            };
            // Programs that wait or end together share a list that was read a moment ago.
            let recent = Instant::now().checked_sub(age);
            moment = recent.map_or(moment, |recent| recent.max(moment));
        }
        {
            // The lock keeps `signal` away until the number of the program is out of `kin`.
            let mut kin = self.kin();
            let status = collect(self.id);
            if ended == Ended::Unknown {
                ended = status;
            }
            kin.let_go();
        }
        self.reached(Stage::Gone(ended));
        (self.on_change)();
    }

    /// Waits before the next look, and says whether someone is in a hurry.
    fn pause(&self, hurry: Duration) -> bool {
        let state = self.lock();
        if state.hurry {
            drop(state);
            std::thread::sleep(hurry);
            return true;
        }
        self.changed
            .wait_timeout_while(state, CALM, |state| !state.hurry)
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .hurry
    }
}

/// Takes the message that a child of the app has ended, which frees its number.
#[cfg(unix)]
fn collect(id: u32) -> Ended {
    use rustix::process::{Pid, WaitOptions, waitpid};
    let pid = i32::try_from(id).ok().and_then(Pid::from_raw);
    if pid.is_none() {
        return Ended::Unknown;
    }
    loop {
        match waitpid(pid, WaitOptions::empty()) {
            Ok(Some((_, status))) => {
                return status
                    .exit_status()
                    .map(Ended::Code)
                    .or_else(|| status.terminating_signal().map(Ended::Signal))
                    .unwrap_or(Ended::Unknown);
            }
            Err(rustix::io::Errno::INTR) => {}
            Ok(None) | Err(_) => return Ended::Unknown,
        }
    }
}

/// Waits until a child of the app has ended, and leaves it to be collected.
///
/// macOS also answers when the child is only stopped, as with Ctrl+Z, and does so again at
/// once for as long as it is. Linux does not answer without `WSTOPPED`.
/// <https://man7.org/linux/man-pages/man2/waitid.2.html>
#[cfg(unix)]
fn wait_for_the_end(id: u32) -> Ended {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
    let Some(pid) = i32::try_from(id).ok().and_then(Pid::from_raw) else {
        return Ended::Unknown;
    };
    loop {
        match waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
        ) {
            Ok(Some(status)) if status.stopped() => wait_while_stopped(pid),
            Ok(status) => {
                return status.map_or(Ended::Unknown, |status| {
                    status
                        .exit_status()
                        .map(Ended::Code)
                        .or_else(|| status.terminating_signal().map(Ended::Signal))
                        .unwrap_or(Ended::Unknown)
                });
            }
            Err(rustix::io::Errno::INTR) => {}
            // Someone else collected it already.
            Err(_gone) => return Ended::Unknown,
        }
    }
}

/// Waits until a stopped child of the app has ended, also when it goes on and stops again.
///
/// A child that ended before this asks is unknown to the queue, so this returns at once.
/// <https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/kqueue.2.html>
#[cfg(target_os = "macos")]
fn wait_while_stopped(pid: rustix::process::Pid) {
    use nix::errno::Errno;
    use nix::sys::event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue};
    let wait = || -> nix::Result<()> {
        let number = usize::try_from(pid.as_raw_nonzero().get()).map_err(|_low| Errno::EINVAL)?;
        let queue = Kqueue::new()?;
        let end = KEvent::new(
            number,
            EventFilter::EVFILT_PROC,
            EvFlags::EV_ADD | EvFlags::EV_ONESHOT,
            FilterFlag::NOTE_EXIT,
            0,
            0,
        );
        // Without a place for answers, an error of the request comes back as the result.
        queue.kevent(&[end], &mut [], None)?;
        let mut told = [end];
        loop {
            match queue.kevent(&[], &mut told, None) {
                Err(Errno::EINTR) => {}
                result => return result.map(drop),
            }
        }
    };
    match wait() {
        Ok(()) | Err(Errno::ESRCH) => {}
        Err(error) => {
            tracing::warn!(%error, "a stopped program is looked at again and again");
            std::thread::sleep(CALM);
        }
    }
}

/// Waits a moment. Linux does not tell of a stopped child, so this is only for a system that
/// does something else than its manual says.
#[cfg(all(unix, not(target_os = "macos")))]
fn wait_while_stopped(_pid: rustix::process::Pid) {
    std::thread::sleep(CALM);
}

#[cfg(windows)]
impl Life {
    /// Asks the program to close its windows. A program without one does not hear it.
    ///
    /// <https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/taskkill>
    fn ask(&self) -> io::Result<()> {
        let taskkill = &self.group.taskkill;
        let asked = super::spawn(
            &Blueprint {
                program: taskkill.clone(),
                arguments: ["/T", "/PID", &self.id.to_string()]
                    .iter()
                    .map(Into::into)
                    .collect(),
                environment: crate::Environment::of_the_app(),
                folder: taskkill.parent().unwrap_or(taskkill).into(),
                input: Input::Nothing,
                output: Output::Ignore,
                errors: Output::Ignore,
            },
            // Windows starts it without help of the app.
            &super::App::at(std::path::Path::new("")),
            Box::new(|| {}),
            // The job holds it, and the wait below ends it soon.
            &|_| Ok(()),
            &|| true,
        )?;
        asked.life.wait(Duration::from_secs(2));
        Ok(())
    }

    fn force(&self) -> io::Result<()> {
        self.group.job.end()
    }

    /// Follows the program until nothing of it is left.
    pub(super) fn follow(&self) {
        let ended = match self.group.program.wait() {
            Ok(status) => Ended::from_status(status),
            Err(error) => {
                tracing::warn!(%error, "the end of a program is not known");
                Ended::Unknown
            }
        };
        self.reached(Stage::ChildrenLeft(ended));
        (self.on_change)();
        // Windows can count a program for a moment after it ended, so the first looks come fast.
        let [mut pause, in_a_hurry] = IN_A_HURRY;
        loop {
            match self.group.job.is_empty() {
                Ok(true) => break,
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(%error, "the job of a program cannot be followed");
                    break;
                }
            }
            let state = self.lock();
            if state.hurry {
                drop(state);
                std::thread::sleep(pause.min(in_a_hurry));
            } else {
                drop(
                    self.changed
                        .wait_timeout_while(state, pause, |state| !state.hurry),
                );
            }
            pause = (pause * 2).min(CALM);
        }
        self.reached(Stage::Gone(ended));
        (self.on_change)();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::spawn::testing;
    use super::super::{App, Blueprint, Input, Output, spawn};
    use super::*;

    /// A program that a person stopped, as with Ctrl+Z, has not ended.
    #[test]
    fn a_stopped_program_goes_on_and_its_end_is_known() {
        use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process, waitid};
        use rustix::time::{ClockId, clock_gettime};

        const LONG: Duration = Duration::from_secs(60);
        const STOPPED: Duration = Duration::from_millis(500);
        let started = spawn(
            &Blueprint {
                program: "/bin/sh".into(),
                arguments: vec!["-c".into(), "kill -STOP $$; exit 7".into()],
                environment: crate::Environment::default(),
                folder: "/".into(),
                input: Input::Nothing,
                output: Output::Ignore,
                errors: Output::Ignore,
            },
            &App::at(&testing::app().expect("a script")),
            Box::new(|| {}),
            &|_| Ok(()),
            &|| true,
        )
        .expect("a program");
        let id = started.life.id();
        let pid = Pid::from_raw(i32::try_from(id).expect("a number")).expect("a number");
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let ended = wait_for_the_end(id);
            tell.send((ended, clock_gettime(ClockId::ThreadCPUTime)))
        });
        // The message of the stop stays, as it does when nobody else asks for it.
        let stop = WaitIdOptions::STOPPED | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(pid), stop).expect("a stopped program");
        assert!(told.recv_timeout(STOPPED).is_err());
        assert_eq!(started.life.ended(), None);
        kill_process(pid, Signal::CONT).expect("a program that goes on");
        let (ended, used) = told.recv_timeout(LONG).expect("an end");
        assert_eq!(ended, Ended::Code(7));
        assert_eq!(started.life.wait(LONG), Some(Ended::Code(7)));
        // Asking again and again would take a large part of the time that it was stopped.
        assert!(used.tv_sec == 0 && used.tv_nsec < 50_000_000, "{used:?}");
    }

    /// The program can end between the two questions.
    #[cfg(target_os = "macos")]
    #[expect(
        clippy::disallowed_types,
        reason = "nobody else may collect this child"
    )]
    #[test]
    fn waiting_for_a_program_that_ended_already_returns() {
        let mut child = std::process::Command::new("/usr/bin/true")
            .spawn()
            .expect("a program");
        assert_eq!(wait_for_the_end(child.id()), Ended::Code(0));
        let pid = i32::try_from(child.id()).expect("a number");
        let pid = rustix::process::Pid::from_raw(pid).expect("a number");
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            wait_while_stopped(pid);
            tell.send(())
        });
        assert!(told.recv_timeout(Duration::from_secs(1)).is_ok());
        child.wait().expect("an end");
    }

    #[test]
    fn a_program_that_cannot_be_asked_is_still_ended() {
        let started = spawn(
            &Blueprint {
                program: "/bin/sleep".into(),
                arguments: vec!["1000".into()],
                environment: crate::Environment::default(),
                folder: "/".into(),
                input: Input::Nothing,
                output: Output::Ignore,
                errors: Output::Ignore,
            },
            &App::at(&testing::app().expect("a script")),
            Box::new(|| {}),
            &|_| Ok(()),
            &|| true,
        )
        .expect("a program");
        let life = &started.life;
        let ended = life.end_with(
            Duration::from_secs(60),
            || Err(io::Error::other("nobody can ask")),
            || life.force(),
        );
        // The system ends what is left over when the assertion fails.
        life.end(Duration::ZERO).expect("an end");
        assert!(matches!(ended, Ok(Ended::Signal(9))), "{ended:?}");
    }
}
