// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use process_wrap::std::ChildWrapper;

#[cfg(windows)]
use super::{Blueprint, Input, Output};
use crate::ending::Ended;
#[cfg(unix)]
use crate::ending::{Force, Kin};

/// How long the system may take to end a process that it has to end.
const FORCED: Duration = Duration::from_secs(5);
/// How often to look whether the children of a program that ended are gone.
#[cfg(unix)]
const CALM: Duration = Duration::from_secs(2);
/// The same, while someone waits for it.
#[cfg(unix)]
const IN_A_HURRY: Duration = Duration::from_millis(15);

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
        self.lock().hurry = true;
        self.changed.notify_all();
        let waits = |stage| !matches!(stage, Stage::Gone(_));
        if !limit.is_zero() && waits(self.stage()) {
            self.ask()?;
            self.wait_while(limit, waits);
        }
        let begun = Instant::now();
        loop {
            if let Stage::Gone(ended) = self.stage() {
                return Ok(ended);
            }
            if begun.elapsed() > FORCED {
                return Err(EndError::StillRunning);
            }
            self.force()?;
            self.wait_while(Duration::from_millis(50), waits);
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

    fn reached(&self, stage: Stage) {
        self.lock().stage = stage;
        self.changed.notify_all();
        (self.on_change)();
    }
}

#[cfg(unix)]
impl Life {
    pub(crate) fn kin(&self) -> MutexGuard<'_, Kin> {
        self.kin.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask(&self) -> io::Result<()> {
        self.kin().signal(Force::Ask)
    }

    fn force(&self) -> io::Result<()> {
        self.kin().signal(Force::End)
    }

    /// Follows the program until nothing of it is left.
    ///
    /// Without a `child`, someone else collects the program.
    pub(super) fn follow(&self, child: Option<Box<dyn ChildWrapper>>) {
        let seen = wait_for_the_end(self.id);
        let ended = {
            // The lock keeps `signal` away until the number of the program is out of `kin`.
            let mut kin = self.kin();
            // Its children are found now, while the number of the session cannot be reused.
            if let Err(error) = kin.look() {
                tracing::warn!(%error, "the children of a program that ended are unknown");
            }
            let ended = match child {
                Some(mut child) => child.wait().map_or(Ended::Unknown, Ended::from_status),
                None => seen,
            };
            kin.let_go();
            ended
        };
        loop {
            let left = self.kin().look();
            match left {
                Ok(false) => return self.reached(Stage::Gone(ended)),
                Ok(true) => {}
                Err(error) => tracing::warn!(%error, "the processes cannot be listed"),
            }
            if self.stage() == Stage::Running {
                self.reached(Stage::ChildrenLeft(ended));
            }
            let state = self.lock();
            if state.hurry {
                drop(state);
                std::thread::sleep(IN_A_HURRY);
            } else {
                drop(
                    self.changed
                        .wait_timeout_while(state, CALM, |state| !state.hurry)
                        .unwrap_or_else(PoisonError::into_inner),
                );
            }
        }
    }
}

/// Waits until a child of the app has ended, and leaves it to be collected.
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
            Ok(status) => {
                return match status {
                    Some(status) => status
                        .exit_status()
                        .map(Ended::Code)
                        .or_else(|| status.terminating_signal().map(Ended::Signal))
                        .unwrap_or(Ended::Unknown),
                    None => Ended::Unknown,
                };
            }
            Err(rustix::io::Errno::INTR) => {}
            // Someone else collected it already.
            Err(_gone) => return Ended::Unknown,
        }
    }
}

#[cfg(windows)]
impl Life {
    /// Asks the program to close its windows. A program without one does not hear it.
    ///
    /// <https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/taskkill>
    fn ask(&self) -> io::Result<()> {
        let taskkill = &self.group.taskkill;
        let asked = super::spawn(
            Blueprint {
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
            Box::new(|| {}),
        )?;
        asked.life.wait(Duration::from_secs(2));
        Ok(())
    }

    fn force(&self) -> io::Result<()> {
        self.group.job.terminate(1)
    }

    /// Follows the program until nothing of it is left.
    pub(super) fn follow(&self, child: Option<Box<dyn ChildWrapper>>) {
        let Some(mut child) = child else {
            return self.reached(Stage::Gone(Ended::Unknown));
        };
        // The outer child waits for the whole job, the inner one for the program.
        let ended = child
            .inner_mut()
            .wait()
            .map_or(Ended::Unknown, Ended::from_status);
        self.reached(Stage::ChildrenLeft(ended));
        if let Err(error) = child.wait() {
            tracing::warn!(%error, "the job of a program cannot be followed");
        }
        self.reached(Stage::Gone(ended));
    }
}
